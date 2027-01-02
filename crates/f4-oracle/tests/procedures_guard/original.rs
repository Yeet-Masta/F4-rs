//! The game's side of the stage: what stands in for the other parts of the game, and how its requests for ways are read.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    detection::Awareness,
    life::{Flight, Interacting},
    packages::{
        inputs::{Inputs, Value, made},
        places::Area,
        targets::found::{Access, Found, FoundObjects},
        tree::{
            Outcome,
            guard::{Deed, Fly, Goal, Maneuver, Route, Stage, Turning, Walk},
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    Link,
    package::{PackageTarget, Procedure, TargetChoice},
};
use f4_navigation::{ClosedDoors, Hazard, HazardKind};
use f4_oracle::{game::Game, shading::Memory};
use f4_world::{ReferenceKey, time::Clock};
use glam::Vec3;

use super::stage::{
    Event, ME, Model, NOW, Object, PLAYER, POSITION_IN_LOADED, area_bytes, call, find_form, function, lock, read,
    reading, room, things, write, written,
};

/// What the game did so far in a frame, and what it gets.
struct Stand {
    model: Option<Model>,
    events: Vec<Event>,
    /// Requests for ways, by the place of their event, as the game still writes into them after it has sent them.
    requests: Vec<(usize, Object, RequestedGoal)>,
    /// What the next request is about.
    goal: RequestedGoal,
    /// The door whose other side was asked for last.
    door: Object,
    door_timer: f32,
    /// All ways that the procedure asked for.
    ways: Vec<Object>,
    /// Those that somebody else asked for.
    other_ways: Vec<Object>,
}

/// What a request for a way is about, as it was given to other parts of the game.
#[derive(Clone, Copy, Debug, Default)]
struct RequestedGoal {
    goal: Option<Goal>,
    /// Position, cell, world and radius for who flies.
    flight: Option<([f32; 3], Object, Object, f32)>,
    heading: f32,
}

static STAND: Mutex<Stand> = Mutex::new(Stand {
    model: None,
    events: Vec::new(),
    requests: Vec::new(),
    goal: RequestedGoal { goal: None, flight: None, heading: 0.0 },
    door: 0,
    door_timer: 0.0,
    ways: Vec::new(),
    other_ways: Vec::new(),
});

fn ask<T>(question: impl FnOnce(&Model) -> T) -> T {
    question(lock(&STAND).model.as_ref().unwrap())
}

fn note(event: Event) {
    lock(&STAND).events.push(event);
}

fn did(deed: Deed) {
    note(Event::Did(deed));
}

fn place_of(object: Object) -> usize {
    things().place_of(object).unwrap()
}

fn vector(position: &[f32; 3]) -> Vec3 {
    Vec3::from_array(*position)
}

/// What stands in for functions of the game. Each has the arguments of the original, as far as it uses them.
mod instead {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn no_number(_: Object, number: u32) -> u32 {
        assert_eq!(number, 0);
        0
    }

    pub extern "win64" fn entrance(_: Object, position: &mut [f32; 3], _: &mut [f32; 3]) {
        *position = [5.0, 7.0, -3.0];
    }

    pub extern "win64" fn level(_: Object) -> i32 {
        ask(|model| model.level as i32)
    }

    pub extern "win64" fn count_as_fleeing(_: Object, flees: bool) {
        did(Deed::CountAsFleeing(flees));
    }

    pub extern "win64" fn is_overburdened(_: Object) -> bool {
        ask(|model| model.is_overburdened)
    }

    /// Gives a package, of which only is asked whether it is one to flee.
    pub extern "win64" fn running_package(_: Object) -> Object {
        const FLEES: u32 = 0x32;
        let package = room(0x20);
        write(package, 0xc0, if ask(|model| model.flees_for_game) { FLEES } else { 1 });
        package
    }

    pub extern "win64" fn greatest_speed(_: Object) -> u32 {
        2
    }

    const MOVEMENT: u16 = 0x77;

    pub extern "win64" fn movement_for(_: Object, _: u32) -> u16 {
        MOVEMENT
    }

    pub extern "win64" fn set_movement(_: Object, movement: u32) {
        assert_eq!(movement as u16, MOVEMENT);
        did(Deed::TakeSpeed);
    }

    pub extern "win64" fn look_at(_: Object, position: &[f32; 3]) {
        did(Deed::LookAt(vector(position)));
    }

    pub extern "win64" fn special_idle(_: Object, _: Object, action: u32) -> bool {
        const ACTION_IDLE: u32 = 0x35;
        assert_eq!(action, ACTION_IDLE);
        did(Deed::StandAround);
        true
    }

    pub extern "win64" fn end_interruption(_: Object, _: bool) {
        did(Deed::EndInterruption);
    }

    pub extern "win64" fn end_movement(_: Object, is_complete: bool) {
        assert!(is_complete);
        did(Deed::EndMovement);
    }

    pub extern "win64" fn stop_idle() {
        did(Deed::StopIdle);
    }

    pub extern "win64" fn is_player_talking(player: Object) -> bool {
        assert_eq!(place_of(player), PLAYER);
        ask(|model| model.is_player_talking)
    }

    pub extern "win64" fn greet(_: Object, _: Object, kind: u32, subkind: u32, whom: Object) {
        assert_eq!((kind, subkind, place_of(whom)), (3, 0x1d, PLAYER));
        did(Deed::ShoutInFlight);
    }

    pub extern "win64" fn door_timer(_: Object) -> f32 {
        lock(&STAND).door_timer
    }

    pub extern "win64" fn set_door_timer(_: Object, seconds: f32) {
        lock(&STAND).door_timer = seconds;
    }

    pub extern "win64" fn change_mount(_: Object, rides: bool) -> bool {
        note(Event::ChangedMount(rides));
        ask(|model| model.changes_mount)
    }

    pub extern "win64" fn may_search(_: Object) -> bool {
        note(Event::AskedToSearch);
        ask(|model| model.may_search)
    }

    pub extern "win64" fn goes_straight(_: Object, from: &[f32; 3], _: &[f32; 3], _: f32) -> bool {
        assert_eq!(vector(from), ask(|model| model.things[ME].position));
        ask(|model| model.goes_straight)
    }

    /// Where the person is, as a place for ways. Only the goal matters here.
    pub extern "win64" fn location_of(_: Object, location: Object, person: Object) -> Object {
        assert_eq!(place_of(person), ME);
        write(location, 0, [0_u32; 11]);
        location
    }

    fn set_goal(location: Object, goal: Goal) -> Object {
        write(location, 0, [0_u32; 11]);
        lock(&STAND).goal.goal = Some(goal);
        location
    }

    pub extern "win64" fn location_near(_: Object, location: Object, position: &[f32; 3], _: Object) -> Object {
        set_goal(location, Goal::Near(vector(position)))
    }

    pub extern "win64" fn location_in(
        _: Object,
        location: Object,
        position: &[f32; 3],
        cell: Object,
        world: Object,
    ) -> Object {
        let (cell, world) = (things().cell_of(cell), things().world_of(world));
        set_goal(location, Goal::Place { position: vector(position), cell, world, heading: None })
    }

    pub extern "win64" fn location_behind(_: Object, location: Object, _: Object) -> Object {
        let door = things().key_of(lock(&STAND).door);
        set_goal(location, Goal::Behind(door))
    }

    /// Each door is its own teleport here.
    pub extern "win64" fn teleport(reference: Object) -> Object {
        reference
    }

    pub extern "win64" fn other_side(door: Object, _: Object) {
        lock(&STAND).door = door;
    }

    pub extern "win64" fn can_create_path() -> bool {
        let door = place_of(lock(&STAND).door);
        ask(|model| model.doors.iter().any(|known| known.place == door && known.can_pass))
    }

    pub extern "win64" fn each_reference(
        _: Object,
        _: Object,
        from: &[f32; 3],
        reach: f32,
        _: Object,
        _: f32,
        visit: unsafe extern "win64" fn(Object, Object) -> bool,
        person: Object,
    ) {
        assert_eq!((vector(from), reach), (ask(|model| model.things[ME].position), 4000.0));
        if ask(|model| model.things[ME].cell.is_none()) {
            return;
        }
        let doors = ask(|model| {
            let places = model.doors.iter().map(|door| door.place);
            places.filter(|&place| !model.things[place].is_gone).collect::<Vec<_>>()
        });
        for place in doors {
            // SAFETY: the game gives a function with this signature, and the person for it.
            if unsafe { visit(things().objects[place], person) } {
                return;
            }
        }
    }

    fn door<T>(reference: Object, question: impl FnOnce(&super::super::stage::Door) -> T) -> T {
        let place = place_of(reference);
        ask(|model| question(model.doors.iter().find(|door| door.place == place).unwrap()))
    }

    pub extern "win64" fn lock_of(reference: Object) -> Object {
        let lock = room(4);
        // The key is never looked at, only whether the person has it.
        write(lock, 8, reference);
        write(lock, 0x10, u8::from(door(reference, |door| door.is_locked)));
        lock
    }

    /// Whether a door, or what somebody guards, belongs to somebody.
    pub extern "win64" fn is_owner(reference: Object, person: Object) -> bool {
        let person = place_of(person);
        if person == ME { door(reference, |door| door.is_own) } else { ask(|model| model.things[person].is_owner) }
    }

    pub extern "win64" fn has_objects(_: Object, key: Object) -> bool {
        door(key, |door| door.has_key)
    }

    pub extern "win64" fn is_in_combat(person: Object) -> bool {
        ask(|model| model.things[place_of(person)].is_no_refuge)
    }

    pub extern "win64" fn can_move(_: Object) -> bool {
        true
    }

    pub extern "win64" fn is_object_dead(_: Object, _: bool) -> bool {
        false
    }

    pub extern "win64" fn sits(_: Object) -> u32 {
        u32::from(ask(|model| model.interacting != Interacting::No))
    }

    pub extern "win64" fn is_mounted(_: Object) -> bool {
        ask(|model| model.is_mounted)
    }

    pub extern "win64" fn body_radius(_: Object) -> f32 {
        ask(|model| model.body_radius)
    }

    pub extern "win64" fn one() -> f32 {
        1.0
    }

    /// Keeps the area in what is remembered of travelling, as the game would.
    pub extern "win64" fn begin_travel(_: Object, area: Object) {
        let bytes = written(|buffer| save_area(buffer, area));
        note(Event::BeganToTravel(bytes));
    }

    pub extern "win64" fn travel(_: Object, context: Object, rides: bool) {
        note(Event::Travelled(rides));
        match ask(|model| model.travel_outcome) {
            Outcome::Succeeded => write(context, 0x10, [true, true]),
            Outcome::Failed => write(context, 0x10, true),
            Outcome::Continues | Outcome::Left => {}
        }
    }

    pub extern "win64" fn mover(_: Object) -> Object {
        let mover = room(2);
        write(mover, 8, things().objects[ME]);
        mover
    }

    /// Notes that the person wants to go a way, and lets them.
    pub extern "win64" fn set_path(_: Object, request: &Object) -> bool {
        const GOING_IS_LATER: u32 = 1;
        let request = *request;
        // The test reads it later, so it has to stay.
        write(request, 8, read::<u32>(request, 8) + 1);
        let accepts = ask(|model| model.accepts_ways);
        let mut stand = lock(&STAND);
        let goal = std::mem::take(&mut stand.goal);
        let place = stand.events.len();
        stand.requests.push((place, request, goal));
        // Its place is taken, and the event is put there at the end of the frame.
        stand.events.push(Event::AskedToSearch);
        stand.ways.push(request);
        if accepts {
            write(things().arbiter, 0x30, request);
            write(things().arbiter, 0x28, GOING_IS_LATER);
        }
        accepts
    }

    pub extern "win64" fn build_request(
        person: Object,
        _: Object,
        position: &[f32; 3],
        cell: Object,
        world: Object,
        radius: f32,
    ) {
        assert_eq!(place_of(person), ME);
        lock(&STAND).goal.flight = Some((*position, cell, world, radius));
    }

    pub extern "win64" fn face(_: Object, target: Object) -> Object {
        lock(&STAND).goal.heading = read(target, 0x10);
        target
    }

    pub extern "win64" fn animate_speed(_: Object) {
        did(Deed::AnimateSpeed);
    }

    pub extern "win64" fn get_up(_: Object) {
        did(Deed::GetUp);
    }

    pub extern "win64" fn can_fly(_: Object) -> bool {
        ask(|model| model.can_fly)
    }

    pub extern "win64" fn is_busy(_: Object) -> bool {
        ask(|model| model.is_busy)
    }

    pub extern "win64" fn model_of(reference: Object) -> Object {
        // The game asks this also when it makes people, before there is a stage.
        let has_model = lock(&STAND).model.as_ref().is_some_and(|model| model.has_model);
        if has_model { reference } else { 0 }
    }

    fn fly(person: Object, flight: u32) -> Flight {
        const FLIGHT: u32 = 7 << 14;
        write(person, 0x130, read::<u32>(person, 0x130) & !FLIGHT | flight << 14);
        Flight::from_number(flight as u8)
    }

    pub extern "win64" fn begin_flight(person: Object, flight: u32) {
        did(Deed::BeginFlight(fly(person, flight)));
    }

    pub extern "win64" fn set_flight(person: Object, flight: u32) -> bool {
        did(Deed::SetFlight(fly(person, flight)));
        true
    }

    pub extern "win64" fn kill(person: Object) {
        did(Deed::Kill(things().key_of(person)));
    }

    pub extern "win64" fn queue_position(_: Object, person: Object, cell: Object, position: &[f32; 3], heading: f32) {
        assert_eq!(place_of(person), ME);
        let cell = things().cell_of(cell);
        did(Deed::Appear { position: vector(position), cell, world: None, heading: Some(heading) });
    }

    /// The last of the steps to appear somewhere.
    pub extern "win64" fn move_to_space(_: Object, cell: Object, world: Object) {
        let (cell, world) = (things().cell_of(cell), things().world_of(world));
        let mut stand = lock(&STAND);
        let appeared = stand.events.iter_mut().rev().find_map(|event| match event {
            Event::Did(Deed::Appear { cell, world, .. }) => Some((cell, world)),
            _ => None,
        });
        let (their_cell, their_world) = appeared.unwrap();
        assert_eq!(*their_cell, cell);
        *their_world = world;
    }

    pub extern "win64" fn flee(
        _: Object,
        from: Object,
        distance: f32,
        goal_radius: f32,
        avoided_radius: f32,
        is_quiet: bool,
        faces_danger: bool,
    ) {
        let from = f4_forms::FormId(read(from, 0x14));
        did(Deed::Flee(made::Flight { from, distance, goal_radius, avoided_radius, is_quiet, faces_danger }));
    }

    pub extern "win64" fn holder(_: Object, handle: &mut u32) -> &mut u32 {
        *handle = ask(|model| model.holder).map_or(0, |place| things().handles[place]);
        handle
    }

    pub extern "win64" fn guard_thing(extra: Object, guard: Object) {
        assert_eq!(place_of(guard), ME);
        let thing = things().objects.iter().position(|&object| read::<Object>(object, 0x100) == extra).unwrap();
        did(Deed::GuardThing(things().keys[thing]));
    }

    pub extern "win64" fn take_target(_: Object, _: Object, handle: &u32) {
        did(Deed::TakeTarget(things().key_of_handle(*handle)));
    }

    /// Goes through everybody whom the person knows, until the game wants no more.
    pub extern "win64" fn each_known(_: Object, search: Object) {
        const VISIT: usize = 0x1_406a_23e0;
        for place in ask(|model| model.known.clone()) {
            let knowledge = room(4);
            write(knowledge, 0x14, things().handles[place]);
            // SAFETY: this is the function that the game calls for each, with this signature.
            let stops = unsafe {
                let visit: unsafe extern "win64" fn(Object, u32, &Object) -> u32 = std::mem::transmute(VISIT);
                visit(search, 0, &knowledge) == 0
            };
            if stops {
                return;
            }
        }
    }

    fn state_of(place: usize) -> Object {
        note(Event::Noticed(things().keys[place]));
        let Some(awareness) = ask(|model| model.things[place].awareness) else { return 0 };
        let Awareness { levels, unobstructed, noticed_at, .. } = awareness;
        let state = room(0xb);
        // What saves have for a time is how far it is from the beginning, if the clock is there.
        write(state, 0x44, noticed_at.saved(Clock::default()));
        write(state, 0x4c, [levels.sight, levels.sound]);
        write(state, 0x50, u32::from(unobstructed) << 3);
        state
    }

    const HIGH_PRIORITY: u32 = 3;

    pub extern "win64" fn look_at_known(knowledge: Object, priority: u32) -> Object {
        assert_eq!(priority, HIGH_PRIORITY);
        let handle = read::<u32>(knowledge, 0x14);
        state_of(things().handles.iter().position(|&known| known == handle).unwrap())
    }

    pub extern "win64" fn look_at_person(_: Object, person: Object, priority: u32) -> Object {
        assert_eq!(priority, HIGH_PRIORITY);
        state_of(place_of(person))
    }

    pub extern "win64" fn is_owned(_: Object) -> bool {
        ask(|model| model.is_owned)
    }

    pub extern "win64" fn is_enemy(_: Object, person: Object, _: bool) -> bool {
        note(Event::AskedWhetherEnemy(things().key_of(person)));
        ask(|model| model.things[place_of(person)].is_enemy)
    }

    pub extern "win64" fn suspects_player(_: Object) -> bool {
        ask(|model| model.suspects_player)
    }

    pub extern "win64" fn suspect_player(_: Object, suspects: bool) {
        did(Deed::SuspectPlayer(suspects));
    }

    pub extern "win64" fn has_keyword(keywords: Object, _: Object) -> bool {
        const KEYWORDS: usize = 0x50;
        ask(|model| model.things[place_of(keywords - KEYWORDS)].has_keyword)
    }

    pub extern "win64" fn faction_rank(person: Object, _: Object, is_player: bool) -> i32 {
        assert_eq!(is_player, place_of(person) == PLAYER);
        ask(|model| model.things[place_of(person)].rank)
    }

    pub extern "win64" fn linked(_: Object, _: Object) -> Object {
        ask(|model| model.linked.filter(|&place| !model.things[place].is_gone))
            .map_or(0, |place| things().objects[place])
    }

    pub extern "win64" fn alias(_: Object, handle: &mut u32) -> &mut u32 {
        *handle = ask(|model| model.alias).map_or(0, |place| things().handles[place]);
        handle
    }

    pub extern "win64" fn warn(
        _: Object,
        person: &u32,
        guarded: Object,
        thing: &u32,
        suspects: Object,
        from: Object,
        warned: Object,
        attacked: Object,
    ) {
        let areas = [guarded, from, warned, attacked].map(|area| written(|buffer| save_area(buffer, area)));
        let all = things();
        let person = all.key_of_handle(*person);
        let thing = Some(all.key_of_handle(*thing)).filter(|&thing| thing != ReferenceKey::default());
        let thing = thing.filter(|&thing| ask(|model| model.thing(thing).is_some()));
        note(Event::Warned(person, thing, suspects != 0, areas));
    }

    pub extern "win64" fn watch(_: Object, person: Object, while_in: Object, until_in: Object) {
        note(Event::Watched(things().key_of(person), [while_in, until_in].map(|area| area != 0)));
    }

    /// Gives what somebody's movement is asked for: which way they go, or how far it still is.
    pub extern "win64" fn part_of_movement(_: Object, name: Object) -> Object {
        const WAYS: usize = 0x1_4659_4838;
        const FOLLOWING: usize = 0x1_4659_48e0;
        match name {
            WAYS => things().arbiter,
            FOLLOWING => read(things().arbiter, FOLLOWER),
            _ => panic!("a part of movement at {name:#x}"),
        }
    }

    pub extern "win64" fn distance_left(_: Object, distance: &mut f32) -> bool {
        *distance = ask(|model| model.distance_left);
        true
    }

    /// Makes an area anew each time, as the game gives those back that it had.
    pub extern "win64" fn area_of_input(input: Object, _: Object) -> Object {
        // SAFETY: `make_input` has put such a list there, which is never freed.
        make_area(unsafe { &*read::<*const Vec<u8>>(input, 8) })
    }

    pub extern "win64" fn target_of_input(input: Object, handle: &mut u32, _: Object) -> &mut u32 {
        let (items, count) = (read::<Object>(input, 0x18 + 0x20), read::<u32>(input, 0x18 + 0x30));
        *handle = if count == 0 { 0 } else { read(items, 8) };
        handle
    }

    pub extern "win64" fn list_of_input(input: Object) -> Object {
        read(input, 0x10)
    }

    pub extern "win64" fn target_of_item(item: Object, handle: &mut u32, _: Object) -> &mut u32 {
        *handle = read(item, 8);
        handle
    }

    pub extern "win64" fn has_more_targets(input: Object) -> bool {
        read::<Object>(input, 0x10) != 0 && read::<u32>(input, 0x18 + 0x30) != 0
    }

    pub extern "win64" fn next_target(input: Object) {
        const ITEM: usize = 0x30;
        let count: u32 = read(input, 0x18 + 0x30);
        if count > 0 {
            write(input, 0x18 + 0x20, read::<Object>(input, 0x18 + 0x20) + ITEM);
            write(input, 0x18 + 0x30, count - 1);
        }
    }
}

/// Where the list of somebody's ways has the other part of their movement here. The game does not use this place.
const FOLLOWER: usize = 0x80;

/// Lets the movement of a person be that of the stage.
pub fn prepare_movement(person: Object, arbiter: Object) {
    const ARBITER: usize = 0x1_4303_0028;
    let (class, movement) = (room(4), room(2));
    write(class, 0x18, function(instead::part_of_movement as *const c_void));
    write(movement, 0, class);
    write(movement, 8, 1_000_000_u32);
    write(person, 0x318, movement);
    write(arbiter, 0, ARBITER);
    let (class, follower) = (room(0x14), room(1));
    write(class, 0x90, function(instead::distance_left as *const c_void));
    write(follower, 0, class);
    write(arbiter, FOLLOWER, follower);
}

/// Puts all stand-ins into the game.
pub fn replace(game: &mut Game) {
    macro_rules! all {
        ($($address:literal $name:ident)*) => { [$(($address, instead::$name as *const c_void),)*] };
    }
    let all = all![
        0x1_4015_2950 nothing 0x1_40cd_b160 no_number 0x1_40cd_b310 no_number 0x1_403b_b0b0 entrance
        0x1_40db_8920 level 0x1_40e7_3bd0 count_as_fleeing 0x1_40d8_7240 is_overburdened
        0x1_40e2_a710 running_package 0x1_4071_8fc0 greatest_speed 0x1_40e2_2e60 movement_for
        0x1_40e2_2fe0 set_movement 0x1_40da_fad0 look_at 0x1_40e3_5510 special_idle
        0x1_40d8_92e0 end_interruption 0x1_4042_ef20 end_movement 0x1_40e3_58c0 stop_idle
        0x1_40eb_2e80 is_player_talking 0x1_40e3_a4d0 greet 0x1_40e2_a1d0 door_timer 0x1_40e2_a1e0 set_door_timer
        0x1_406c_0d00 change_mount 0x1_406a_2e00 may_search 0x1_406a_2df0 nothing 0x1_410b_4a90 goes_straight
        0x1_40d7_1b70 nothing 0x1_4076_8570 location_of 0x1_4076_8700 location_near 0x1_4076_8860 location_in
        0x1_4076_88e0 location_behind 0x1_4047_fc20 teleport 0x1_400e_0160 other_side
        0x1_4248_ddb0 can_create_path 0x1_4011_25e0 each_reference 0x1_4047_fee0 lock_of 0x1_4047_f770 is_owner
        0x1_40d9_0410 has_objects 0x1_40df_f280 is_in_combat 0x1_40d8_9c60 can_move 0x1_4040_f520 is_object_dead
        0x1_40dc_2ac0 sits 0x1_4002_4370 is_mounted 0x1_40dc_36b0 body_radius
        0x1_40d8_75d0 one 0x1_40d8_75a0 one 0x1_40d8_7570 one 0x1_40d8_72f0 one
        0x1_4070_2750 begin_travel 0x1_4070_2790 travel 0x1_40da_dfb0 mover
        0x1_40da_e310 set_path 0x1_40da_e680 set_path 0x1_40da_f050 build_request 0x1_4250_35e0 face
        0x1_406e_63c0 animate_speed 0x1_40d9_6a70 get_up 0x1_40d7_1c70 can_fly 0x1_40e0_0e60 is_busy
        0x1_4040_5e50 model_of 0x1_40da_c770 begin_flight 0x1_40db_8230 set_flight 0x1_40d7_8330 kill
        0x1_4040_c060 nothing 0x1_40d5_b990 queue_position 0x1_4040_d170 move_to_space
        0x1_40d9_5a50 flee 0x1_4008_b660 holder 0x1_4009_75b0 guard_thing 0x1_40e2_a2a0 take_target
        0x1_406e_3240 each_known 0x1_40f5_d620 look_at_known 0x1_40da_a340 look_at_person
        0x1_4047_f0b0 is_owned 0x1_40d9_06e0 is_enemy 0x1_40e7_60b0 suspects_player 0x1_40e7_60d0 suspect_player
        0x1_403f_6db0 has_keyword 0x1_40da_3a30 faction_rank 0x1_4048_1000 linked
        0x1_405d_cf60 alias 0x1_405d_ce70 alias 0x1_40d8_06e0 warn 0x1_40d8_1990 watch
    ];
    for (address, function) in all.into_iter().chain([(0x1_4015_2c90, find_form as *const c_void)]) {
        // SAFETY: the stand-ins have the signatures of the originals, or leave out arguments that they do not use.
        unsafe { game.replace(address, function) };
    }
}

/// Lets the game do what it does when it starts, as far as it is needed here.
pub fn prepare(game: &Game) {
    const SAVING: usize = 0x1_45a7_35c8;
    /// Two places where the game has the player.
    const PLAYER_OBJECTS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    // Tells the game's classes of what packages consist of, and of areas.
    call!(game, 0x1_406b_2eb0, fn());
    write(SAVING, 0, Box::leak(Memory::new()).address());
    for place in PLAYER_OBJECTS {
        write(place, 0, things().objects[PLAYER]);
    }
}

/// Gives the game what it reads by itself.
pub fn apply(model: &Model) {
    const CLOCK: usize = 0x1_45ac_7a08;
    const IS_SCENE_BUSY: usize = 0x1_45aa_4258;
    write(CLOCK, 0, NOW);
    write(IS_SCENE_BUSY, 0, u32::from(model.is_scene_busy));
    let arbiter = things().arbiter;
    if model.has_other_way {
        let other = room(0x28);
        write(other, 8, 1_000_000_u32);
        write(other, 0, room(4));
        write(arbiter, 0x30, other);
        lock(&STAND).other_ways.push(other);
    }
    write(
        arbiter,
        0x28,
        match model.stage {
            Stage::Failed => 0_u32,
            Stage::Queued => 1,
            Stage::Going => 2,
            Stage::Arrived => 3,
        },
    );
    lock(&STAND).model = Some(model.clone());
}

/// Lets the game begin without any way.
pub fn forget_ways(door_timer: f32) {
    write(things().arbiter, 0x30, 0_usize);
    let mut stand = lock(&STAND);
    stand.ways.clear();
    stand.other_ways.clear();
    stand.door_timer = door_timer;
}

pub fn door_timer() -> f32 {
    lock(&STAND).door_timer
}

/// The number of a way, by its request. It is the place among all that were asked for, counted from 1. 0 is none, and
/// those of somebody else have higher numbers.
pub fn way_number(request: Object) -> u32 {
    const OTHERS: u32 = 1_000_000;
    let stand = lock(&STAND);
    let place = |ways: &[Object]| ways.iter().position(|&known| known == request).map(|place| place as u32);
    if request == 0 {
        return 0;
    }
    let own = place(&stand.ways).map(|place| place + 1);
    own.or_else(|| place(&stand.other_ways).map(|place| place + OTHERS)).unwrap()
}

/// The way that the person goes now.
pub fn current_way() -> u32 {
    way_number(read(things().arbiter, 0x30))
}

/// Runs something in the game, and gives what it did.
pub fn watch(model: &Model, game: &Game, action: impl FnOnce()) -> Vec<Event> {
    call!(game, 0x1_41b1_2b10, fn(u32), model.seed);
    lock(&STAND).events.clear();
    lock(&STAND).requests.clear();
    action();
    let (mut events, requests) = {
        let mut stand = lock(&STAND);
        (std::mem::take(&mut stand.events), std::mem::take(&mut stand.requests))
    };
    for (place, request, goal) in requests {
        events[place] = Event::SetOut(route(game, model, request, goal));
    }
    events
}

/// Reads a request of the game.
fn route(game: &Game, model: &Model, request: Object, goal: RequestedGoal) -> Route {
    const FLEE: usize = 0x1_4079_2010;
    const FLY: usize = 0x1_4079_26c0;
    const ACTION: usize = 0x1_4079_32a0;
    const HOVER: usize = 0x1_4079_3e60;
    const ORBIT: usize = 0x1_4079_5bd0;
    const PASSES_GOAL: u8 = 1;
    const HALTS: u8 = 2;
    const HAS_HEADING: u8 = 4;
    let class = call!(game, read::<usize>(read(request, 0), 8), fn(Object) -> u32, request);
    let is = |kind: usize| class == call!(game, kind, fn() -> u32);
    let flags: u8 = read(request, 0x83);
    if let Some((position, cell, world, radius)) = goal.flight {
        assert_eq!(read::<u32>(request, 0x140), things().handles[ME]);
        let maneuver = if is(HOVER) {
            Maneuver::Hover { heading: goal.heading }
        } else if is(ORBIT) {
            assert_eq!(read::<f32>(request, 0x160), radius);
            let direction = [None, Some(Turning::Clockwise), Some(Turning::Counterclockwise)];
            Maneuver::Orbit { direction: direction[read::<u32>(request, 0x164) as usize] }
        } else if is(ACTION) {
            const GRAB: u32 = 0x3b;
            assert_eq!(read::<u32>(request, 0x160), GRAB);
            let target = things().key_of_handle(read(request, 0x164));
            Maneuver::Grab { target, ignores_collisions: read(request, 0x190) }
        } else {
            assert!(is(FLY));
            if flags & (PASSES_GOAL | HALTS) == HALTS { Maneuver::Halt } else { Maneuver::Arrive }
        };
        let (cell, world) = (things().cell_of(cell), things().world_of(world));
        return Route::Fly(Fly { position: vector(&position), cell, world, radius, maneuver });
    }
    assert_eq!(read::<u8>(request, 0x3b) & 3, 1, "it has the heading of the person");
    assert_eq!(read::<u16>(request, 0xba) & 1, 1, "it may end before the goal");
    assert_eq!(read::<f32>(request, 0x40), model.things[ME].heading);
    let goal = if is(FLEE) { Goal::Away(read(request, 0x140)) } else { goal.goal.unwrap() };
    let goal = match goal {
        Goal::Place { position, cell, world, .. } => {
            let heading = (flags & HAS_HEADING != 0).then(|| [read(request, 0x48), read(request, 0x54)]);
            Goal::Place { position, cell, world, heading }
        }
        goal => goal,
    };
    let hazards: Object = read(request, 0x98);
    let (first, count) = (read::<Object>(hazards, 0), read::<u32>(hazards, 0x10));
    let hazard = |place: usize| {
        let node = first + place * 0x24;
        assert_eq!(read::<u32>(node, 0x20), 0, "a sphere");
        let position = vector(&read(node, 0));
        Hazard { position, radius: read(node, 0x18), cost: read(node, 0x1c), kind: HazardKind::Sphere }
    };
    Route::Walk(Walk {
        goal,
        radius: read(request, 0x8c),
        hazards: (0..count as usize).map(hazard).collect(),
        closed_doors: match read::<u32>(request, 0xd8) >> 2 & 3 {
            2 => ClosedDoors::Avoid,
            3 => ClosedDoors::IfAllowed,
            other => panic!("{other} for doors"),
        },
        passes_goal: flags & PASSES_GOAL != 0,
        keeps_speed: read::<Object>(request, 0x100) != 0,
    })
}

/// Makes an area of the game from the bytes of a save.
fn make_area(bytes: &[u8]) -> Object {
    const LOAD: usize = 0x1_4000_1250;
    let buffer = reading(bytes);
    // SAFETY: the signatures were compared with the machine code.
    unsafe {
        let load: unsafe extern "win64" fn(Object) -> Object = std::mem::transmute(LOAD);
        let area = load(buffer.address());
        assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, bytes.len());
        if area != 0 {
            // The game does this when all forms are there.
            let finish: unsafe extern "win64" fn(Object) = std::mem::transmute(read::<usize>(read(area, 0), 0xd0));
            finish(area);
        }
        area
    }
}

/// The game's area for one of ours, or 0 for none.
pub fn area_of(area: Option<&Area>, model: &Model) -> Object {
    area.map_or(0, |area| make_area(&area_bytes(Some(area), model)))
}

/// Writes an area of the game into a save, with a byte before it that says whether there is one.
pub fn save_area(buffer: Object, area: Object) {
    const SAVE: usize = 0x1_4002_ab20;
    // SAFETY: the signature was compared with the machine code.
    unsafe {
        let save: unsafe extern "win64" fn(Object, Object) = std::mem::transmute(SAVE);
        save(buffer, area);
    }
}

pub fn bytes_of_area(area: Object) -> Vec<u8> {
    written(|buffer| save_area(buffer, area))
}

/// An input for both sides.
#[derive(Clone, Debug)]
pub enum Input {
    Missing,
    Float(f32),
    Bool(bool),
    Area(Area),
    /// A reference that can be gone.
    Reference(Option<usize>),
    Objects(Vec<usize>),
    Target(PackageTarget),
}

impl Input {
    pub fn float(random: &mut Random, values: &[f32]) -> Self {
        if random.below(5) == 0 { Self::Missing } else { Self::Float(super::stage::one_of(random, values)) }
    }

    pub fn bool(random: &mut Random) -> Self {
        [Self::Missing, Self::Bool(false), Self::Bool(true)][random.below(3) as usize].clone()
    }

    pub fn people(random: &mut Random, places: std::ops::Range<u32>) -> Self {
        let mut any = || (places.start + random.below(places.len() as u32)) as usize;
        let some = [any(), any(), any()];
        match random.below(6) {
            0 => Self::Reference(None),
            1 | 2 => Self::Reference(Some(some[0])),
            count => Self::Objects(some[..count as usize - 2].into()),
        }
    }
}

/// The inputs of a procedure, as ours has them.
pub fn our_inputs(inputs: &[Input]) -> (Procedure, Inputs) {
    let mut ours = Inputs::default();
    let mut procedure = Procedure::default();
    for (number, input) in (0..).zip(inputs) {
        let value = match input {
            Input::Missing => None,
            Input::Float(value) => Some(Value::Float(*value)),
            Input::Bool(value) => Some(Value::Bool(*value)),
            Input::Area(area) => Some(Value::Area(*area)),
            Input::Reference(place) => {
                let id = place.map(|place| f4_forms::FormId(read(things().objects[place], 0x14)));
                let who = TargetChoice::Reference(id.map(Link::new));
                Some(Value::Reference(PackageTarget { who, value: 0 }))
            }
            Input::Objects(places) => {
                let mut objects = FoundObjects::default();
                for (distance, &place) in places.iter().enumerate() {
                    let found = Found {
                        reference: things().keys[place],
                        item: None,
                        count: 1,
                        access: Access::Free,
                        distance: distance as f32,
                        radius: 0.0,
                    };
                    objects.add(found, &Default::default());
                }
                Some(Value::Objects(objects))
            }
            Input::Target(target) => Some(Value::Target(*target)),
        };
        procedure.inputs.push(value.as_ref().map(|_| number));
        if let Some(value) = value {
            ours.set(number, value);
        }
    }
    (procedure, ours)
}

/// A procedure of the game, with what it gets and remembers.
pub struct Theirs {
    pub procedure: Object,
    pub state: Object,
    context: Object,
    params: Object,
    inputs: Vec<Object>,
}

/// Where a context says that a procedure is finished, and that it succeeded.
const IS_FINISHED: usize = 0x10;

impl Theirs {
    /// `class` is the table of functions of the procedure.
    pub fn new(class: usize, state: Object) -> Self {
        let (procedure, context, params) = (room(8), room(6), room(8));
        write(procedure, 0, class);
        // The inputs are there and not their numbers.
        write(procedure, 0x20, true);
        write(params, 0, things().objects[ME]);
        write(params, 8, things().form(super::stage::QUEST));
        write(params, 0x18, room(6));
        write(context, 0, [params, state]);
        Self { procedure, state, context, params, inputs: Vec::new() }
    }

    /// Gives new inputs to the procedure.
    pub fn set_inputs(&mut self, inputs: &[Input], model: &Model) {
        self.inputs = inputs.iter().map(|input| make_input(input, model)).collect();
        let list = room(inputs.len());
        for (place, &input) in self.inputs.iter().enumerate() {
            write(list, place * 8, input);
        }
        write(self.procedure, 8, list);
    }

    /// Lets the list of an input begin one object early, and end one early.
    ///
    /// To keep an eye on somebody, the game goes on to the next object before it looks at the first one. So it leaves
    /// that out, and looks at one behind the end, where anything can be. With this it looks at all of them.
    pub fn start_list_early(&self, place: usize) {
        let list = self.inputs[place] - 8 + 0x18;
        write(list, 0x20, read::<Object>(list, 0x20) - 0x30);
    }

    pub fn procedure(&self) -> Object {
        self.procedure
    }

    pub fn context(&self) -> Object {
        self.context
    }

    /// How many objects are left in an input.
    pub fn objects_left(&self, place: usize) -> usize {
        read::<u32>(self.inputs[place] - 8, 0x18 + 0x30) as usize
    }

    fn begin_frame(&self, model: &Model) {
        write(self.context, IS_FINISHED, [false, false]);
        write(self.params, 0x28, model.seconds);
        write(self.params, 0x2c, model.level);
        let package: Object = read(self.params, 0x18);
        write(package, 0x24, u32::from(model.has_speed) << 13);
    }

    /// Calls a function that gets the procedure and the context, and gives how it went.
    pub fn run(&self, game: &Game, model: &Model, function: usize) -> (Outcome, Vec<Event>) {
        self.begin_frame(model);
        let events = watch(model, game, || {
            call!(game, function, fn(Object, Object), self.procedure, self.context);
        });
        let outcome = match read::<[bool; 2]>(self.context, IS_FINISHED) {
            [false, _] => Outcome::Continues,
            [true, true] => Outcome::Succeeded,
            [true, false] => Outcome::Failed,
        };
        (outcome, events)
    }

    /// Calls the function that puts somebody elsewhere, and gives whether they could be put there.
    pub fn arrive(&self, game: &Game, model: &Model, function: usize, is_safe: bool) -> (bool, Vec<Event>) {
        const IS_SAFE: usize = 0x1f;
        const COULD: usize = 0x20;
        self.begin_frame(model);
        let visitor = room(8);
        write(visitor, IS_SAFE, [is_safe, true]);
        let events = watch(model, game, || {
            call!(game, function, fn(Object, Object, Object), self.procedure, self.context, visitor);
        });
        (read(visitor, COULD), events)
    }

    /// Ends the procedure.
    pub fn stop(&self, game: &Game, model: &Model, function: usize) -> Vec<Event> {
        let person = things().objects[ME];
        watch(model, game, || call!(game, function, fn(Object, &Object), self.state, &person))
    }
}

fn make_input(input: &Input, model: &Model) -> Object {
    /// Places and targets are parts of the inputs of the game.
    const PART: usize = 8;
    let handles = |places: &[usize]| places.iter().map(|&place| things().handles[place]).collect::<Vec<_>>();
    match input {
        Input::Missing => 0,
        Input::Float(value) => {
            let input = room(4);
            write(input, 0x10, *value);
            input
        }
        Input::Bool(value) => {
            let input = room(4);
            write(input, 8, u8::from(*value) << 1);
            input
        }
        Input::Area(area) => {
            let (class, input) = (room(2), room(2));
            write(class, 8, function(instead::area_of_input as *const c_void));
            let bytes = Box::leak(Box::new(area_bytes(Some(area), model)));
            write(input, 0, [class, (&raw const *bytes).expose_provenance()]);
            input + PART
        }
        Input::Reference(place) => {
            let handle = place.map_or(0, |place| things().handles[place]);
            make_targets(&[handle], false) + PART
        }
        Input::Objects(places) => make_targets(&handles(places), true) + PART,
        Input::Target(target) => {
            let input = room(4);
            write(input, 0x10, make_target(target));
            input
        }
    }
}

/// An input about somebody, which has a list of them or is only about one.
fn make_targets(handles: &[u32], is_list: bool) -> Object {
    let (class, item_class, input) = (room(12), room(6), room(12));
    write(class, 0x20, function(instead::target_of_input as *const c_void));
    write(class, 0x40, function(instead::has_more_targets as *const c_void));
    write(class, 0x48, function(instead::next_target as *const c_void));
    write(class, 0x58, function(instead::list_of_input as *const c_void));
    write(item_class, 0x20, function(instead::target_of_item as *const c_void));
    // There is room for one more before the first, for `Theirs::start_list_early`.
    let items = room(handles.len() * 6 + 6) + 0x30;
    for (place, &handle) in handles.iter().enumerate() {
        write(items, place * 0x30, item_class);
        write(items, place * 0x30 + 8, handle);
    }
    write(input, 0, class);
    // The game finds its list through another object.
    let list = room(1);
    write(list, 0, input + 0x18);
    write(input, 0x10, if is_list { list } else { 0 });
    write(input, 0x18 + 0x20, items);
    write(input, 0x18 + 0x30, handles.len() as u32);
    input
}

pub fn make_target(target: &PackageTarget) -> Object {
    let form = |link: Option<Link<f4_forms::Any>>| link.map_or(0, |link| things().form(link.id)) as u64;
    let handle = |link: Option<Link<f4_forms::Any>>| {
        let place =
            link.and_then(|link| things().objects.iter().position(|&object| read::<u32>(object, 0x14) == link.id.0));
        place.map_or(0, |place| things().handles[place]).into()
    };
    let (kind, value): (u8, u64) = match target.who {
        TargetChoice::Reference(link) => (0, handle(link)),
        TargetChoice::Object(link) => (1, form(link)),
        TargetChoice::Kind(number) => (2, number.into()),
        TargetChoice::Linked(link) => (3, form(link)),
        TargetChoice::Alias(number) => (4, number.into()),
        TargetChoice::Interrupt(number) => (5, number.into()),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Keyword(link) => (7, form(link)),
        TargetChoice::Aliases(number) => (8, number.into()),
        TargetChoice::Nobody => (u8::MAX, 0),
    };
    let object = room(4);
    write(object, 0, kind);
    write(object, 8, value);
    write(object, 0x10, target.value);
    object
}
