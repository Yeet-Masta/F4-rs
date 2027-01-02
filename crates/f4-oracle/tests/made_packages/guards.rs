//! Guards: where they stand, whom they warn and when they attack.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    life::{KnockedDown, LifeState},
    packages::{
        made::GuardDuty,
        old::{
            deeds::{Deed, Post, PostGoal},
            guard::{Guardian, Intruder, Manner, Orders, Round, Sentinel, Strictness, Whereabouts},
        },
    },
};
use f4_core::random::Random;
use f4_forms::package::PlaceChoice;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    doings::{
        BUILD_WALK, END_INTERRUPTION, GUARD_THING, HAS_WAY_FAILED, IS_BUSY_WITH_OTHER, IS_ON_WAY, IS_WAY_DONE, Me,
        RUNNING_PACKAGE, TAKE_TARGET, USES_FURNITURE, WALK, all_stubs, as_made_up, deed, instead as general, vector,
    },
    stage::{
        ME, Object, PEOPLE, PLAYER, World, apply, call, chance, key, lock, one_of, position, read, room, seeds, stage,
        things, write,
    },
    stubs::{answer, calls, fake, pointing, reset, stub, stubs, with_stubs},
};

const GUARD: usize = 0x1_40e4_7d80;
const WATCH: usize = 0x1_40e5_ca40;
const TAKE_POST: usize = 0x1_40e3_10d0;

const IS_IMMOBILE: usize = 0x1_40da_75a0;
const IS_STOPPING: usize = 0x1_40da_f820;
const PACKAGE_DATA: usize = 0x1_40e7_2d30;
const GUARD_DATA: usize = 0x1_4071_b6b0;
const DETECTION_LEVEL: usize = 0x1_40da_a580;
const DETECTION: usize = 0x1_40da_a340;
const FLEES: usize = 0x1_40e3_b720;
const ATTACKS: usize = 0x1_40e3_b430;
const ANGRY: usize = 0x1_40d8_7870;
const STAYS_PUT: usize = 0x1_4014_ceb0;
const PERSON_RECORD: usize = 0x1_40da_4320;
const FIRST_PACKAGE: usize = 0x1_40e7_2bb0;
const FIRST_DATA: usize = 0x1_40e7_2d10;
const DOES_FIRST: usize = 0x1_40e7_38e0;
const INITIAL_TARGET: usize = 0x1_4071_a0a0;
const PLACE_RADIUS: usize = 0x1_4071_a940;
const TARGET_RADIUS: usize = 0x1_4072_95d0;
const PLACE_KIND: usize = 0x1_4072_6610;
const AT_PLACE: usize = 0x1_4072_6700;
const LINKED: usize = 0x1_4048_1000;
const START_ROOM: usize = 0x1_40d7_5490;
const VALUES: usize = 0x1_4006_b1f0;
const ADD_CHANGE: usize = 0x6e_0001;
const IS_IN_WARNED: usize = 0x6e_0002;
const IS_IN_GUARDED: usize = 0x6e_0003;
const IS_IN_ATTACKED: usize = 0x6e_0004;
const IS_AT_WARNING_PLACE: usize = 0x6e_0005;
const IS_AT_PLACE: usize = 0x6e_0006;
/// Stands for the pace, which has numbers with a fraction.
const HURRY: usize = 0x6e_0007;

const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
const TIMER: usize = 0x1_45ac_7a08;

/// Where the game has what a guard remembers.
mod field {
    pub const STATE: usize = 8;
    pub const WARNED: usize = 0xc;
    pub const WARNINGS: usize = 0x10;
    pub const SINCE_WARNING: usize = 0x14;
    pub const WARNED_AREA: usize = 0x18;
    pub const GUARDED_AREA: usize = 0x20;
    pub const ATTACKED_AREA: usize = 0x28;
    pub const WARNING_PLACE: usize = 0x38;
    pub const INTERRUPTS: usize = 0x40;
    pub const IS_GESTURING: usize = 0x41;
}

/// What the stand-ins here need besides the answers.
#[derive(Clone, Copy, Debug, Default)]
struct Asked {
    /// Who wants to move: the guard, and the other one.
    moves: [bool; 2],
    /// Aggression and confidence.
    values: [f32; 2],
    warning_radius: f32,
    /// What holds the target.
    holder: u32,
    found: Object,
}

static ASKED: Mutex<Asked> =
    Mutex::new(Asked { moves: [false; 2], values: [0.0; 2], warning_radius: 0.0, holder: 0, found: 0 });
/// Where the ways lead that the game asked for, and how near is near enough.
static GOALS: Mutex<Vec<([f32; 3], f32)>> = Mutex::new(Vec::new());
static HURRIES: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);
static WARNING_POSITION: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

mod instead {
    use super::*;

    pub extern "win64" fn moves(state: Object) -> bool {
        let is_other = state != things().objects[ME] + 0x128;
        lock(&ASKED).moves[usize::from(is_other)]
    }
    pub extern "win64" fn value(_: Object, place: usize) -> f32 {
        lock(&ASKED).values[place - 1]
    }
    pub extern "win64" fn warning_radius(_: Object) -> f32 {
        lock(&ASKED).warning_radius
    }
    pub extern "win64" fn warning_position(_: Object) -> Object {
        WARNING_POSITION.lock().unwrap().as_ptr().expose_provenance()
    }
    pub extern "win64" fn no_reference(_: Object, handle: &mut u32) -> Object {
        *handle = 0;
        std::ptr::from_mut(handle).expose_provenance()
    }
    pub extern "win64" fn holder(_: Object, handle: &mut u32) -> Object {
        *handle = lock(&ASKED).holder;
        std::ptr::from_mut(handle).expose_provenance()
    }
    /// Somebody new to warn.
    pub extern "win64" fn find(_: Object, finder: Object) {
        write(finder, 0x18, lock(&ASKED).found);
    }
    pub extern "win64" fn pace(_: Object, _: Object, near: f32, middle: f32, far: f32) -> u32 {
        *lock(&HURRIES) = [near, middle, far];
        stub::<HURRY>(0, 0, 0, 0, 0, 0, 0, 0);
        0x41
    }
    pub extern "win64" fn take_target(process: Object, person: Object, target: &u32) {
        write(process, 0xbc, *target);
        pointing::<TAKE_TARGET>(process, person, target);
    }
    pub extern "win64" fn build_way(_: Object, _: Object, position: &[f32; 3], _: Object, _: Object, radius: f32) {
        lock(&GOALS).push((*position, radius));
    }
    /// Who has nothing to do first any more does nothing first.
    pub extern "win64" fn end(a: Object, b: usize) {
        stub::<END_INTERRUPTION>(a, b, 0, 0, 0, 0, 0, 0);
        answer(FIRST_PACKAGE, 0);
    }
}

fn guard_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let more = stubs! {
        0x1_40da_75a0 0x1_40da_f820 0x1_40e7_2d30 0x1_4071_b6b0 0x1_40da_a580 0x1_40da_a340 0x1_40e3_b720 0x1_40e3_b430
        0x1_40d8_7870 0x1_4014_ceb0 0x1_40da_4320 0x1_40e7_2bb0 0x1_40e7_2d10 0x1_40e7_38e0 0x1_4071_a0a0
        0x1_4071_a940 0x1_4072_95d0 0x1_4072_6610 0x1_4072_6700 0x1_4048_1000 0x1_40d7_5490 0x1_40d7_5470
        0x1_4006_b1f0 0x1_40e7_03c0 0x1_40e6_2ec0 0x1_40e4_5650 0x1_40e2_aaa0 0x1_40e4_6aa0 0x1_40da_a730
        0x1_4009_75b0 0x1_403b_3220 0x1_406a_2310 0x1_40e3_bc40
    };
    let special = [
        (0x1_424c_bac0, it::moves as *const c_void),
        (0x1_4008_b660, it::holder as *const c_void),
        (0x1_406e_3240, it::find as *const c_void),
        (0x1_40e3_bae0, it::pace as *const c_void),
        (BUILD_WALK, it::build_way as *const c_void),
        (TAKE_TARGET, it::take_target as *const c_void),
        (END_INTERRUPTION, it::end as *const c_void),
    ];
    // Each class of references writes down by itself that something changed.
    let changes = [ME, PEOPLE].map(|place| {
        let class: Object = read(things().objects[place], 0);
        (read::<Object>(class, 0x68), stub::<ADD_CHANGE> as *const c_void)
    });
    let changes = if changes[0].0 == changes[1].0 { &changes[..1] } else { &changes[..] };
    all_stubs().into_iter().chain(more.iter().copied()).chain(special).chain(changes.iter().copied()).collect()
}

/// Our guard, who writes down what they do.
struct Ours {
    did: Vec<Deed>,
    notices: bool,
    attacks: bool,
    flees: bool,
}

impl Sentinel for Ours {
    fn act(&mut self, deed: Deed) {
        self.did.push(deed);
    }
    fn notices(&mut self, _: ReferenceKey) -> bool {
        self.notices
    }
    fn attacks(&mut self, person: ReferenceKey) -> bool {
        self.did.push(Deed::Fight(person));
        self.attacks
    }
    fn flees(&mut self, _: ReferenceKey) {
        self.flees = true;
    }
}

/// Everything about a guard, for both sides.
#[derive(Clone, Debug)]
struct Scene {
    duty: GuardDuty,
    guardian: Guardian,
    intruder: Option<Intruder>,
    whereabouts: Whereabouts,
    most_warnings: Option<i32>,
    notices: bool,
    attacks: bool,
}

/// What the game has of it.
struct Theirs {
    duty: Object,
    package: Object,
}

fn has_reference(goal: PlaceChoice) -> bool {
    !matches!(goal, PlaceChoice::Start | PlaceChoice::Here)
}

impl Scene {
    fn new(random: &mut Random, world: &World) -> Self {
        let person = 1 + random.below(PEOPLE as u32 - 1) as usize;
        let thing = &world.things[person];
        let is_known = !chance(random, 10);
        let lies = !matches!(thing.knocked_down as u8, 0 | 7);
        let is_out = matches!(thing.life, LifeState::Dying | LifeState::Unconscious) || thing.life.is_dead();
        let intruder = (is_known && !thing.is_gone).then(|| Intruder {
            person: key(person),
            position: thing.position,
            is_helpless: is_out || lies || thing.is_paralyzed,
            is_moving: chance(random, 2),
            is_in_warned_area: chance(random, 2),
            is_in_guarded_area: chance(random, 2),
            is_in_attacked_area: chance(random, 5),
        });
        let position = world.things[ME].position;
        let heading = intruder.map_or(0.0, |intruder| {
            f4_core::maths::raw_heading(intruder.position - position).unwrap_or(0.0)
                + one_of(random, &[0.0, 0.0, 0.3, -0.34, 0.36, 2.0])
        });
        let duty = GuardDuty {
            is_waiting: !chance(random, 4),
            warned: is_known.then(|| key(person)),
            warnings: random.integer_between(0, 5),
            since_warning: one_of(random, &[0.0, 0.5, 4.9, 5.0, 7.0, 10.0]),
            interrupts: chance(random, 3),
            is_gesturing: chance(random, 4),
            ..GuardDuty::default()
        };
        let place = one_of(
            random,
            &[
                None,
                Some(PlaceChoice::Here),
                Some(PlaceChoice::Start),
                Some(PlaceChoice::Linked(None)),
                Some(PlaceChoice::Reference(None)),
            ],
        );
        let any = |random: &mut Random| {
            let place = random.below(super::stage::COUNT as u32) as usize;
            (!chance(random, 3) && !world.things[place].is_gone).then(|| key(place))
        };
        let radius = |random: &mut Random| random.below(200) as f32;
        let has_target_radius = chance(random, 2);
        let whereabouts = Whereabouts {
            warning_radius: chance(random, 3).then(|| radius(random)),
            place: place.map(|place| (place, radius(random))),
            at_place: any(random).filter(|_| place.is_some_and(has_reference)),
            chosen: any(random),
            target: any(random),
            target_radius: has_target_radius.then(|| radius(random)),
        };
        let guardian = Guardian {
            person: key(ME),
            position,
            heading,
            seconds: random.between(0.0, 1.5),
            is_moving: chance(random, 2),
            can_move: !chance(random, 4),
            is_on_way: chance(random, 3),
            is_speaking: chance(random, 5),
            is_armed: chance(random, 2),
            stays_armed: chance(random, 2),
            is_timid: chance(random, 4),
            is_own_package: chance(random, 2),
            manner: Manner {
                can_gesture: chance(random, 2),
                is_player_greeted: chance(random, 6),
                stays_put: chance(random, 4),
                has_warning_place: false,
            },
        };
        Self {
            duty,
            guardian,
            intruder,
            whereabouts,
            most_warnings: one_of(random, &[None, Some(1), Some(4)]),
            notices: !chance(random, 4),
            attacks: !chance(random, 4),
        }
    }

    /// Lets the game have the same.
    fn set(&self, me: &Me) -> Theirs {
        const IS_ALERT: usize = 0x573;
        const SPEAKS: usize = 0x438;
        const WEAPON: usize = 0x134;
        const GREETED: usize = 0xdfd;
        const GENERIC: usize = 0xc0;
        const TARGET: usize = 0xbc;
        const OWN_DATA: usize = 0x28;
        const VALUE_OWNER: usize = 0x58;
        const START: usize = 0x2d8;

        let Guardian { manner, .. } = self.guardian;
        let handle = |person: Option<ReferenceKey>| person.map_or(0, |person| things().handles[place_of(person)]);
        let area = |function| fake(1, &[(0x28, function)]);
        let duty = room(9);
        write(duty, field::STATE, u32::from(self.duty.is_waiting));
        write(duty, field::WARNED, handle(self.duty.warned));
        write(duty, field::WARNINGS, self.duty.warnings);
        write(duty, field::SINCE_WARNING, self.duty.since_warning);
        write(duty, field::WARNED_AREA, area(stub::<IS_IN_WARNED> as *const c_void));
        write(duty, field::GUARDED_AREA, area(stub::<IS_IN_GUARDED> as *const c_void));
        write(duty, field::ATTACKED_AREA, area(stub::<IS_IN_ATTACKED> as *const c_void));
        write(duty, field::INTERRUPTS, self.duty.interrupts);
        write(duty, field::IS_GESTURING, self.duty.is_gesturing);
        if let Some(radius) = self.whereabouts.warning_radius {
            lock(&ASKED).warning_radius = radius;
            let place = [
                (0x28, stub::<IS_AT_WARNING_PLACE> as *const c_void),
                (0x38, instead::warning_position as *const c_void),
                (0x40, stub::<START_ROOM> as *const c_void),
                (0x58, instead::warning_radius as *const c_void),
                (0x90, instead::no_reference as *const c_void),
            ];
            write(duty, field::WARNING_PLACE, fake(1, &place));
        }
        write(me.process, 0, [read::<Object>(me.process, 0), room(0x98), me.high]);
        write(me.process, OWN_DATA, if self.guardian.is_own_package { duty } else { 0 });
        write(me.high, IS_ALERT, 7_u8);
        write(me.high, SPEAKS, if self.guardian.is_speaking { room(1) } else { 0 });
        let weapon: u32 = read(me.object, WEAPON);
        write(me.object, WEAPON, weapon & !0xe | if self.guardian.is_armed { 3 << 1 } else { 1 << 1 });
        write(things().objects[PLAYER], GREETED, if manner.is_player_greeted { 0x10_u8 } else { 0 });
        write(me.process, GENERIC, handle(self.whereabouts.chosen));
        write(me.process, TARGET, handle(self.whereabouts.target));
        write(FRAME_SECONDS, 0, self.guardian.seconds);
        write(me.object, VALUE_OWNER, read::<Object>(fake(1, &[(8, instead::value as *const c_void)]), 0));
        write(me.object, START, [9000.0_f32, 9001.0, 9002.0]);
        *lock(&WARNING_POSITION) = [8000.0, 8001.0, 8002.0];
        *lock(&general::HEADING) = self.guardian.heading;
        let timid = if self.guardian.is_timid { [0.0, 0.0] } else { [0.0, 1.0] };
        {
            let mut asked = lock(&ASKED);
            asked.moves = [self.guardian.is_moving, self.intruder.is_some_and(|intruder| intruder.is_moving)];
            asked.values = timid;
            (asked.holder, asked.found) = (0, 0);
        }

        let package = self.answer(me, duty);
        Theirs { duty, package }
    }

    /// Has the stand-ins give the answers for it. Returns the package.
    fn answer(&self, me: &Me, duty: Object) -> Object {
        const PLACE: usize = 0x38;
        const PACKAGE_TARGET: usize = 0x40;
        const KIND: usize = 0x24;
        const OWN_PACKAGE: usize = 0x18;
        const GUARDS: u8 = 14;

        let object = |person: Option<ReferenceKey>| person.map_or(0, |person| things().objects[place_of(person)]);
        reset();
        let values = room(0x20);
        write(values, 0x10, 1_usize);
        write(values, 0x98, 2_usize);
        answer(VALUES, values);
        answer(0x1_4006_b2a0, room(0x400));
        answer(IS_IMMOBILE, (!self.guardian.can_move).into());
        let stops = self.guardian.is_on_way && self.guardian.seconds > 1.0;
        answer(IS_STOPPING, stops.into());
        answer(IS_ON_WAY, (self.guardian.is_on_way && !stops).into());
        let flags = room(8);
        write(flags, 0x24, if self.guardian.stays_armed { 1_u32 << 23 } else { 0 });
        answer(PACKAGE_DATA, flags);
        let package = fake(0x20, &[(0x250, stub::<IS_AT_PLACE> as *const c_void)]);
        write(package, KIND, GUARDS);
        write(package, PLACE, if self.whereabouts.place.is_some() { room(4) } else { 0 });
        write(package, PACKAGE_TARGET, if self.whereabouts.target_radius.is_some() { room(4) } else { 0 });
        write(me.process, OWN_PACKAGE, package);
        write(me.process, 0x20, package);
        answer(RUNNING_PACKAGE, package);
        answer(FIRST_PACKAGE, if self.duty.interrupts { package } else { 0 });
        answer(FIRST_DATA, duty);
        answer(DOES_FIRST, self.duty.interrupts.into());
        if let Some(most) = self.most_warnings {
            let said = room(4);
            write(said, 0xc, most);
            answer(GUARD_DATA, said);
        }
        answer(DETECTION_LEVEL, self.notices.into());
        answer(ATTACKS, self.attacks.into());
        answer(PERSON_RECORD, room(0x40));
        answer(IS_BUSY_WITH_OTHER, (!self.guardian.manner.can_gesture).into());
        answer(STAYS_PUT, self.guardian.manner.stays_put.into());
        if let Some(intruder) = self.intruder {
            answer(IS_IN_WARNED, intruder.is_in_warned_area.into());
            answer(IS_IN_GUARDED, intruder.is_in_guarded_area.into());
            answer(IS_IN_ATTACKED, intruder.is_in_attacked_area.into());
        }
        if let Some((place, radius)) = self.whereabouts.place {
            let kind = match place {
                PlaceChoice::Here => 2,
                PlaceChoice::Start => 3,
                PlaceChoice::Linked(_) => 6,
                _ => 0,
            };
            answer(PLACE_KIND, kind);
            answer(PLACE_RADIUS, radius as usize);
            answer(if kind == 6 { LINKED } else { AT_PLACE }, object(self.whereabouts.at_place));
        }
        answer(TARGET_RADIUS, self.whereabouts.target_radius.unwrap_or_default() as usize);
        answer(START_ROOM, things().objects[PEOPLE]);
        package
    }

    fn orders<'a>(&self, strictness: &'a Strictness, interrupts: bool) -> Orders<'a> {
        let post = self.whereabouts.post(key(ME), interrupts);
        Orders { post, most_warnings: self.most_warnings, strictness }
    }

    fn ours(&self) -> Ours {
        Ours { did: Vec::new(), notices: self.notices, attacks: self.attacks, flees: false }
    }
}

fn place_of(person: ReferenceKey) -> usize {
    things().keys.iter().position(|&known| known == person).unwrap()
}

/// What the game did, in the same words as ours. `sees` is whether it also changed how alert the person is.
fn what_they_did(me: &Me, scene: &Scene, world: &World) -> (Vec<Deed>, bool) {
    let mut goals = std::mem::take(&mut *lock(&GOALS)).into_iter();
    let warned = scene.intruder.map(|intruder| intruder.person);
    let (mut did, mut flees, mut is_angry) = (Vec::new(), false, None);
    for call in calls() {
        let [first, second, third, ..] = call.arguments;
        did.push(match call.function {
            WALK => {
                const GOAL_FLAGS: usize = 0x83;
                assert_eq!(read::<u8>(second, GOAL_FLAGS) & 3, 2);
                let (goal, radius) = goals.next().unwrap();
                let position = vector(goal);
                // A way to somebody is either to warn them or to guard them, and the radius tells which.
                if let Some(warned) = warned.filter(|_| radius == 450.0) {
                    assert_eq!(position, world.things[place_of(warned)].position);
                    Deed::Approach(warned, radius)
                } else {
                    let goal = if position == Vec3::new(8000.0, 8001.0, 8002.0) {
                        PostGoal::WarningPlace
                    } else if position == Vec3::new(9000.0, 9001.0, 9002.0) {
                        PostGoal::Start
                    } else {
                        // Several may be at the same position.
                        let expected = scene.whereabouts.post(key(ME), scene.duty.interrupts);
                        match expected.map(|post| post.goal) {
                            Some(goal @ PostGoal::Reference(it)) if world.things[place_of(it)].position == position => {
                                goal
                            }
                            _ => panic!("nobody has to go to {position}: {expected:?}"),
                        }
                    };
                    Deed::TakePost(Post { goal, radius })
                }
            }
            HURRY => {
                let [distance, near, far] = *lock(&HURRIES);
                assert_eq!(distance, 0.0);
                Deed::Hurry { near, far }
            }
            FLEES => {
                flees = true;
                continue;
            }
            ATTACKS => {
                assert_eq!(Some(things().place_of(third)), warned.map(place_of));
                Deed::Fight(warned.unwrap())
            }
            ANGRY => {
                is_angry = Some(second as u8 != 0);
                continue;
            }
            GUARD_THING => Deed::GuardThing(holder_of(first)),
            _ => match deed(&call) {
                Some(deed) => deed,
                None => continue,
            },
        });
    }
    let fights_player = did.contains(&Deed::Fight(key(PLAYER)));
    assert_eq!(is_angry, fights_player.then_some(true));
    assert!(!did.iter().any(|deed| matches!(deed, Deed::Fight(_))) || !flees);
    assert_eq!(read::<Object>(me.object, 0x300), me.process);
    (did, flees)
}

/// Whose list of extra data this is.
fn holder_of(list: Object) -> ReferenceKey {
    const EXTRA: usize = 0x100;
    let place = things().objects.iter().position(|&object| read::<Object>(object, EXTRA) == list).unwrap();
    key(place)
}

/// What a guard remembers in the game.
fn their_duty(theirs: &Theirs, ours: &GuardDuty) -> GuardDuty {
    GuardDuty {
        is_waiting: read::<u32>(theirs.duty, field::STATE) == 1,
        warned: things().key_of_handle(read(theirs.duty, field::WARNED)),
        warnings: read(theirs.duty, field::WARNINGS),
        since_warning: read(theirs.duty, field::SINCE_WARNING),
        is_gesturing: read(theirs.duty, field::IS_GESTURING),
        ..ours.clone()
    }
}

/// What a guard does that only changes a switch in the game.
fn is_switch(deed: &Deed) -> bool {
    matches!(deed, Deed::StayAlert(_))
}

/// Whether the person stays alert, if that changed.
fn alertness(me: &Me) -> Option<bool> {
    const IS_ALERT: usize = 0x573;
    match read::<u8>(me.high, IS_ALERT) {
        7 => None,
        is_alert => Some(is_alert != 0),
    }
}

/// Runs something for many scenes.
fn with_scenes(count: u32, mut action: impl FnMut(&f4_oracle::game::Game, &Me, &mut Random, &World, Scene)) {
    let mut game = stage();
    with_stubs(&mut game, &guard_stubs(), |game| {
        as_made_up(|me| {
            for seed in seeds(count) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                (world.has_process, world.things[ME].life) = (true, LifeState::Alive);
                (world.things[ME].knocked_down, world.things[ME].is_paralyzed) = (KnockedDown::No, false);
                for thing in &mut world.things {
                    (thing.is_disabled, thing.is_deleted, thing.room) = (false, false, 0);
                }
                // So far apart that guards go to somebody.
                if chance(&mut random, 2) {
                    world.things[ME].position = position(&mut random) + Vec3::X * 3000.0;
                }
                apply(&world);
                write(me.object, 0x300, me.process);
                let scene = Scene::new(&mut random, &world);
                action(game, me, &mut random, &world, scene);
            }
        });
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn guards_take_the_same_posts() {
    let strictness = Strictness::default();
    let mut posts = 0;
    with_scenes(3000, |game, me, _, world, scene| {
        let theirs = scene.set(me);
        call!(game, TAKE_POST, fn(Object, Object, Object), me.process, me.object, theirs.duty);
        let (did, _) = what_they_did(me, &scene, world);
        let (mut duty, mut ours) = (scene.duty.clone(), scene.ours());
        let orders = scene.orders(&strictness, scene.duty.interrupts);
        duty.take_post(orders.post, scene.guardian.can_move, &mut ours);
        assert_eq!(ours.did, did, "{scene:?}");
        assert_eq!(duty, their_duty(&theirs, &duty), "{scene:?}");
        posts += did.len();
    });
    assert!(posts > 1000, "{posts}");
}

#[test]
#[ignore = "needs the game's executable"]
fn guards_warn_and_attack_the_same() {
    let strictness = Strictness::default();
    let (mut warned, mut fought, mut fled, mut approached) = (0, 0, 0, 0);
    with_scenes(8000, |game, me, _, world, scene| {
        let theirs = scene.set(me);
        call!(game, WATCH, fn(Object, Object, Object), me.process, me.object, theirs.duty);
        let (did, flees) = what_they_did(me, &scene, world);
        let (mut duty, mut ours) = (scene.duty.clone(), scene.ours());
        let mut guardian = scene.guardian;
        guardian.manner.has_warning_place =
            scene.whereabouts.warning_radius.is_some() && !scene.duty.interrupts && guardian.is_own_package;
        let orders = scene.orders(&strictness, scene.duty.interrupts);
        duty.watch(&guardian, scene.intruder.as_ref(), &orders, &mut ours);
        let alert =
            ours.did.iter().rev().find_map(|deed| if let Deed::StayAlert(is) = deed { Some(*is) } else { None });
        ours.did.retain(|deed| !is_switch(deed));
        assert_eq!(ours.did, did, "{scene:?}");
        assert_eq!((ours.flees, alert), (flees, alertness(me)), "{scene:?}");
        assert_eq!(duty, their_duty(&theirs, &duty), "{scene:?}");
        let count = |is: fn(&Deed) -> bool| usize::from(did.iter().any(is));
        warned += count(|deed| matches!(deed, Deed::Say(..)));
        fought += count(|deed| matches!(deed, Deed::Fight(_)));
        approached += count(|deed| matches!(deed, Deed::Approach(..)));
        fled += usize::from(flees);
    });
    assert!(warned > 200 && fought > 200 && fled > 100 && approached > 200, "{warned} {fought} {fled} {approached}");
}

#[test]
#[ignore = "needs the game's executable"]
fn guards_go_on_the_same() {
    const LAST_NOTICED: usize = 0x44;
    const NOW: f32 = 100.0;
    let strictness = Strictness::default();
    let mut ended = 0;
    with_scenes(8000, |game, me, random, world, mut scene| {
        let any = |random: &mut Random| {
            let place = random.below(super::stage::COUNT as u32) as usize;
            (!world.things[place].is_gone).then_some(place)
        };
        let (target, holder) = (any(random), if chance(random, 4) { any(random) } else { None });
        let thing = holder.or(target).unwrap_or(ME);
        if chance(random, 2) {
            scene.whereabouts.target = Some(key(thing));
        }
        // Somebody new to warn is the one whom the scene is about.
        let found = scene.intruder.filter(|_| chance(random, 2)).map(|intruder| intruder.person);
        if found.is_some() && chance(random, 2) {
            scene.duty.warned = None;
        }
        let is_close = !chance(random, 4);
        let (has_arrived, is_lost) = (chance(random, 2), chance(random, 5));
        let (at_warning_place, at_place, uses_furniture) = (chance(random, 2), chance(random, 2), chance(random, 6));
        let unnoticed = one_of(random, &[None, Some(1.0), Some(5.0), Some(6.0)]);

        let theirs = scene.set(me);
        if !is_close {
            write(me.process, 0x10, 0_usize);
        }
        // The game takes what guards from what they do first, or from their package.
        write(me.process, 0x28, if scene.duty.interrupts && !scene.guardian.is_own_package { 0 } else { theirs.duty });
        scene.guardian.is_own_package = read::<Object>(me.process, 0x28) == theirs.duty;
        answer(INITIAL_TARGET, target.map_or(0, |target| things().objects[target]));
        {
            let mut asked = lock(&ASKED);
            asked.holder = holder.map_or(0, |holder| things().handles[holder]);
            asked.found = found.map_or(0, |found| things().objects[place_of(found)]);
        }
        answer(USES_FURNITURE, uses_furniture.into());
        answer(IS_WAY_DONE, has_arrived.into());
        answer(HAS_WAY_FAILED, is_lost.into());
        answer(IS_AT_WARNING_PLACE, at_warning_place.into());
        answer(IS_AT_PLACE, at_place.into());
        write(TIMER, 0, NOW);
        let detection = room(0x10);
        write(detection, LAST_NOTICED, NOW - unnoticed.unwrap_or_default());
        answer(DETECTION, if unnoticed.is_some() { detection } else { 0 });
        let before = scene.whereabouts.target;
        call!(game, GUARD, fn(Object, Object), me.process, me.object);

        scene.whereabouts.target = Some(key(thing));
        let (did, flees) = what_they_did(me, &scene, world);
        let position = |place: usize| world.things[place].position;
        let distance_squared = position(ME).distance_squared(position(thing));
        let round = Round {
            is_close,
            thing: key(thing),
            target: before,
            uses_furniture,
            interrupts: scene.duty.interrupts,
            at_post: scene.whereabouts.is_at_post(at_warning_place, at_place, distance_squared),
            has_arrived,
            is_lost,
            unnoticed,
        };
        let (mut duty, mut ours) = (scene.duty.clone(), scene.ours());
        let mut guardian = scene.guardian;
        guardian.manner.has_warning_place =
            scene.whereabouts.warning_radius.is_some() && !scene.duty.interrupts && guardian.is_own_package;
        let orders = scene.orders(&strictness, scene.duty.interrupts);
        duty.guard(&round, &guardian, found, |_| scene.intruder, &orders, &mut ours);
        let alert =
            ours.did.iter().rev().find_map(|deed| if let Deed::StayAlert(is) = deed { Some(*is) } else { None });
        ours.did.retain(|deed| !is_switch(deed));
        assert_eq!(ours.did, did, "{scene:?} {round:?}");
        assert_eq!((ours.flees, alert), (flees, alertness(me)), "{scene:?} {round:?}");
        assert_eq!(duty, their_duty(&theirs, &duty), "{scene:?} {round:?}");
        ended += usize::from(did.contains(&Deed::EndInterruption));
        assert_eq!(read::<u8>(theirs.package, 0x24), 14);
    });
    assert!(ended > 200, "{ended}");
}
