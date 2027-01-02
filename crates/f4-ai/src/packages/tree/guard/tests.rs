//! A room with numbers that one can check by hand, and what would crash the original. That the game does the same is
//! tested in `f4-oracle`.

use f4_core::random::Random;
use f4_forms::{
    FormId, Forms, Link,
    cell::Cell,
    faction::Faction,
    keyword::Keyword,
    package::{PackageTarget, Procedure, TargetChoice},
    quest::Quest,
    world::World,
};
use f4_navigation::{ClosedDoors, Hazard, HazardKind};
use f4_world::{Reference, ReferenceKey, References, time::Clock};
use glam::Vec3;

use super::{
    Asked, Deed, Doer, Given, Goal, Others, Route, Stage, Walk, Way,
    flee::{Doorway, Flee, Fugitive, Panic, Runner},
    stay_away::{Margin, StayAway},
    suspicion::{Bearing, Strangers},
    watch::{Guard, KeepAnEyeOn, Sentry, Vigilance, Watcher},
};
use crate::{
    detection::{Awareness, Levels},
    life::{Interacting, LifeState},
    packages::{
        choose::Closeness,
        inputs::{Inputs, Value},
        places::{Area, Finder, Fixed, Kind, Nearness, Presence, Space, Spot, Surroundings},
        targets::found::{Access, Found, FoundObjects},
        tree::{Outcome, Turn},
    },
};

const ROOM: FormId = FormId(0x900);

/// People in one room. The first one does a procedure, and the second one is the player.
struct Room {
    references: References,
    people: Vec<(ReferenceKey, Vec3, LifeState)>,
}

impl Room {
    fn new(positions: &[Vec3]) -> Self {
        let mut references = References::default();
        let people = positions
            .iter()
            .zip(0x800..)
            .map(|(&position, id)| (references.add(Reference::actor(FormId(id))).unwrap(), position, LifeState::Alive));
        let people = people.collect();
        Self { references, people }
    }

    fn key(&self, place: usize) -> ReferenceKey {
        self.people[place].0
    }

    fn person(&self, key: ReferenceKey) -> Option<&(ReferenceKey, Vec3, LifeState)> {
        self.people.iter().find(|(known, ..)| *known == key)
    }

    /// An input about several people, in this order.
    fn objects(&self, places: &[usize]) -> Value {
        let mut objects = FoundObjects::default();
        for (distance, &place) in places.iter().enumerate() {
            let (reference, distance) = (self.key(place), distance as f32);
            let found = Found { reference, item: None, count: 1, access: Access::Free, distance, radius: 0.0 };
            objects.add(found, &Nearness::default());
        }
        Value::Objects(objects)
    }
}

impl Surroundings for Room {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.references.key(id)
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.references.get(reference).map(Reference::id)
    }
    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let &(_, position, _) = self.person(reference)?;
        Some(Presence {
            position,
            angle: Vec3::ZERO,
            scale: 1.0,
            cell: Some(Link::new(ROOM)),
            space: Some(Space::Room(Link::new(ROOM))),
            is_cell_loaded: true,
            base: None,
            kind: Kind::Actor,
            shape: None,
            radius: 0.0,
            is_absent: false,
            can_move: true,
            floats: false,
        })
    }
    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        Some(Space::Room(cell))
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }
    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

impl Others for Room {
    fn player(&self) -> ReferenceKey {
        self.key(1)
    }
    fn is_dead(&self, reference: ReferenceKey) -> bool {
        self.person(reference).is_some_and(|(.., life)| life.is_dead())
    }
}

impl Strangers for Room {
    fn bearing(&self, person: ReferenceKey) -> Bearing {
        Bearing { life: self.person(person).unwrap().2, ..Bearing::default() }
    }
    fn has_keyword(&self, _: ReferenceKey, _: Link<Keyword>) -> bool {
        false
    }
    fn faction_rank(&self, _: ReferenceKey, _: Link<Faction>) -> Option<i32> {
        None
    }
    fn holder(&self, _: ReferenceKey) -> Option<ReferenceKey> {
        None
    }
    fn is_owned(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_owner(&self, _: ReferenceKey, _: ReferenceKey) -> bool {
        false
    }
}

/// Somebody who notes what they do.
struct Actor {
    random: Random,
    way: Option<Way>,
    routes: Vec<Route>,
    deeds: Vec<Deed>,
    door_timer: f32,
    known: Vec<ReferenceKey>,
    awareness: Awareness,
}

impl Actor {
    fn new() -> Self {
        Self {
            random: Random::new(1),
            way: None,
            routes: Vec::new(),
            deeds: Vec::new(),
            door_timer: 9.0,
            known: Vec::new(),
            awareness: Awareness::default(),
        }
    }
}

impl Doer for Actor {
    fn way(&self) -> Option<Way> {
        self.way
    }
    fn set_out(&mut self, route: Route) -> Asked {
        self.routes.push(route);
        let id = slotmap::KeyData::from_ffi(1 << 32 | self.routes.len() as u64).into();
        self.way = Some(Way { id, stage: Stage::Queued, distance_left: 0.0, is_grab: false });
        Asked { id, is_accepted: true }
    }
    fn act(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
}

impl Fugitive for Actor {
    type Travel = ();

    fn begin_travel(&mut self, _: &Area) {}
    fn travel(&mut self, (): &mut (), _: bool, _: &mut Turn) -> Outcome {
        Outcome::Continues
    }
    fn stop_travel(&mut self, (): ()) {}
    fn change_mount(&mut self, _: bool) -> bool {
        false
    }
    fn may_search_way(&mut self) -> bool {
        true
    }
    fn door_timer(&mut self) -> &mut f32 {
        &mut self.door_timer
    }
    fn is_player_talking(&self) -> bool {
        false
    }
    fn is_no_refuge(&self, _: ReferenceKey) -> bool {
        false
    }
    fn can_go_straight_to(&self, _: Vec3) -> bool {
        true
    }
    fn doors_within(&self, _: f32) -> Vec<Doorway> {
        Vec::new()
    }
    fn can_get_behind(&self, _: ReferenceKey) -> bool {
        false
    }
}

impl Watcher for Actor {
    fn known(&self) -> Vec<ReferenceKey> {
        self.known.clone()
    }
    fn notice(&mut self, _: ReferenceKey) -> Option<Awareness> {
        Some(self.awareness)
    }
    fn is_enemy(&mut self, _: ReferenceKey) -> bool {
        true
    }
    fn suspects_player(&self) -> bool {
        true
    }
}

const RUNNER: Runner = Runner {
    closeness: Closeness::High,
    seconds: 0.5,
    interacting: Interacting::No,
    is_mounted: false,
    is_overburdened: false,
    flees_for_game: false,
    is_persistent: false,
    cannot_open_doors: false,
    body_radius: 10.0,
};

/// Runs `action` with these inputs for the first person, where nothing stands for no input.
fn give<const COUNT: usize, T>(
    room: &Room,
    values: [Option<Value>; COUNT],
    action: impl FnOnce(&mut Given<'_, Room>) -> T,
) -> T {
    let (mut procedure, mut inputs) = (Procedure::default(), Inputs::default());
    for (number, value) in (0..).zip(values) {
        procedure.inputs.push(value.is_some().then_some(number));
        if let Some(value) = value {
            inputs.set(number, value);
        }
    }
    let nearness = Nearness::default();
    let finder = Finder { person: room.key(0), quest: None, inputs: &|_| None, world: room, nearness: &nearness };
    action(&mut Given { procedure: &procedure, inputs: &mut inputs, finder: &finder })
}

fn area(radius: f32) -> Area {
    let space = Some(Space::Room(Link::new(ROOM)));
    Area::Fixed(Fixed { position: Vec3::ZERO, space, radius, heading: None, prefers_soft_path: false })
}

#[test]
fn people_run_straight_away_from_danger() {
    // They are 50 units away, and run to 500.
    let room = Room::new(&[Vec3::new(30.0, 40.0, 7.0), Vec3::ZERO]);
    let inputs = [
        Some(room.objects(&[1])),
        None,
        Some(Value::Bool(true)),
        Some(Value::Float(120.0)),
        Some(Value::Float(200.0)),
        Some(Value::Float(500.0)),
    ];
    let (mut flee, mut actor) = (Flee::default(), Actor::new());
    let outcome =
        give(&room, inputs, |given| flee.go_on(given, &RUNNER, &Panic::default(), &mut actor, &mut Turn::default()));
    assert_eq!(outcome, Outcome::Continues);
    let Route::Walk(Walk { goal: Goal::Near(goal), radius, hazards, closed_doors, .. }) = &actor.routes[0] else {
        panic!("{:?}", actor.routes)
    };
    assert!(goal.abs_diff_eq(Vec3::new(300.0, 400.0, 7.0), 1e-3), "{goal}");
    assert_eq!((*radius, *closed_doors), (120.0, ClosedDoors::IfAllowed));
    // They are in the hazard already, so it ends where their body begins.
    let [Hazard { position, radius, cost, kind: HazardKind::Sphere }] = hazards[..] else { panic!("{hazards:?}") };
    assert_eq!((position, cost), (Vec3::ZERO, 40_000.0));
    assert!((radius - (2549.0_f32.sqrt() - 10.0)).abs() < 1e-3, "{radius}");
    assert!(actor.deeds.contains(&Deed::ShoutInFlight));
    assert!((3.0..=5.0).contains(&flee.silence), "{}", flee.silence);
}

#[test]
fn nobody_flees_from_nobody() {
    // To somebody, whom saves can have without an area. The original crashes.
    let room = Room::new(&[Vec3::ZERO, Vec3::X, Vec3::X * 900.0]);
    let inputs = [None, None, Some(Value::Bool(true))];
    let mut flee = Flee { refuge: Some(room.key(2)), ..Flee::default() };
    let mut actor = Actor::new();
    give(&room, inputs, |given| flee.go_on(given, &RUNNER, &Panic::default(), &mut actor, &mut Turn::default()));
    assert_eq!(actor.routes, []);
}

#[test]
fn who_stays_away_flees_a_little_farther() {
    let room = Room::new(&[Vec3::ZERO, Vec3::X * 299.0]);
    let inputs = || {
        let distances = [300.0, 50.0, 80.0].map(|distance| Some(Value::Float(distance)));
        let [distance, goal_radius, avoided_radius] = distances;
        [Some(room.objects(&[1])), distance, goal_radius, avoided_radius]
    };
    let (mut stay, mut actor) = (StayAway::default(), Actor::new());
    give(&room, inputs(), |given| stay.go_on(given, Closeness::High, &Margin::default(), &mut actor));
    let [Deed::Flee(flight)] = &actor.deeds[..] else { panic!("{:?}", actor.deeds) };
    assert_eq!((flight.from, flight.distance), (FormId(0x801), 325.0));
    // A goal cannot be smaller than what counts as near.
    assert_eq!((flight.goal_radius, flight.avoided_radius), (100.0, 80.0));

    let far = Room::new(&[Vec3::ZERO, Vec3::X * 300.0]);
    actor.deeds.clear();
    give(&far, inputs(), |given| StayAway::default().go_on(given, Closeness::High, &Margin::default(), &mut actor));
    assert_eq!(actor.deeds, []);
}

#[test]
fn guards_warn_the_first_who_is_too_close() {
    let mut room = Room::new(&[Vec3::ZERO, Vec3::X * 500.0, Vec3::X * 90.0, Vec3::X * 190.0, Vec3::X * 20.0]);
    room.people[2].2 = LifeState::Dead;
    let mut actor = Actor::new();
    actor.known = (1..5).map(|place| room.key(place)).collect();
    actor.awareness.levels = Levels { sight: 1, sound: -5 };
    let inputs = [Some(Value::Area(area(100.0))), None, Some(Value::Float(200.0)), None, None];
    let sentry = Sentry { closeness: Closeness::High, is_scene_busy: false, clock: Clock::default() };
    let mut guard = Guard::default();
    let outcome =
        give(&room, inputs, |given| guard.go_on(given, &sentry, &Vigilance::default(), &Forms::default(), &mut actor));
    assert_eq!(outcome, Outcome::Continues);
    // The player is too far away, and the next one is dead.
    let [Deed::Warn(warning)] = &actor.deeds[..] else { panic!("{:?}", actor.deeds) };
    assert_eq!((warning.person, warning.thing), (room.key(3), None));
}

#[test]
fn who_keeps_an_eye_on_others_looks_at_all_of_them() {
    // The original would leave out the first one, and look at one behind the last.
    let room = Room::new(&[Vec3::ZERO, Vec3::X, Vec3::Y * 10.0]);
    let inputs = [Some(room.objects(&[2])), Some(Value::Area(area(100.0)))];
    let mut clock = Clock::default();
    clock.advance(3.0);
    let mut actor = Actor::new();
    actor.awareness.noticed_at = f4_world::time::TimeStamp::now(clock);
    give(&room, inputs, |given| KeepAnEyeOn::default().go_on(given, Closeness::High, &mut actor));
    let [Deed::Watch { target, until_in: None, .. }] = actor.deeds[..] else { panic!("{:?}", actor.deeds) };
    assert_eq!(target, room.key(2));
}

#[test]
fn a_guard_without_anybody_to_suspect_suspects_nobody() {
    let room = Room::new(&[Vec3::ZERO, Vec3::X]);
    let mut actor = Actor::new();
    actor.known = vec![room.key(1)];
    actor.awareness.levels = Levels { sight: 1, sound: 1 };
    let target = PackageTarget { who: TargetChoice::Interrupt(1), value: 0 };
    let inputs = [Some(Value::Area(area(100.0))), Some(Value::Target(target)), None, None, None];
    let sentry = Sentry { closeness: Closeness::High, is_scene_busy: false, clock: Clock::default() };
    give(&room, inputs, |given| {
        Guard::default().go_on(given, &sentry, &Vigilance::default(), &Forms::default(), &mut actor)
    });
    assert_eq!(actor.deeds, []);
}
