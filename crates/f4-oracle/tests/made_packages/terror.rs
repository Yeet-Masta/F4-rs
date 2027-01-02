//! People who flee while the player sees them.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    life::{KnockedDown, LifeState},
    packages::{
        made::{Escape, TIME_BETWEEN_DOORS},
        old::{
            deeds::{Deed, Remark},
            flee::{Fugitive, Other, Progress, Terror},
        },
        tree::guard::flee::Panic,
    },
};
use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{
    beginnings::{more_stubs, with_worlds},
    doings::{
        ANIMATE, GO_ON, HALT, HAS_WAY_FAILED, IS_BUSY_WITH_OTHER, IS_ON_WAY, IS_WAY_DONE, MOVER, Me, PLAY_ACTION,
        RETREAT, RUNNING_PACKAGE, SAY, WALK, own, vector,
    },
    escape,
    stage::{
        COUNT, ME, Object, PEOPLE, PLAYER, World, apply, call, chance, key, lock, one_of, read, room, things, write,
    },
    stubs::{answer, calls, fake, stub, stubs},
};

const FIND_DOOR: usize = 0x1_40f5_45f0;
const GO_TO: usize = 0x1_40da_e3f0;
const TELEPORT: usize = 0x1_4047_fc20;
const PLACE_RADIUS: usize = 0x1_4071_a940;
const IS_OVERLOADED: usize = 0x1_40d8_7240;
const IS_POINTLESS: usize = 0x1_40f5_4900;
const ATTACKS_PLAYER: usize = 0x1_40d9_06e0;
const WAITS_FOR_WAY: usize = 0x1_40da_f7e0;
const HAS_WAY: usize = 0x1_40da_f7a0;
const CAN_MOVE: usize = 0x1_40d8_9c60;
const IS_CONVERSATION: usize = 0x1_40eb_2e80;
const FIGHTS: usize = 0x1_5000_0020;
/// The time until somebody chats again.
const CHAT_TIME: f32 = 7.5;

/// What the stand-ins need besides the answers.
#[derive(Clone, Copy, Debug, Default)]
struct Asked {
    /// How the person is on a way, before and after they set out.
    progress: [Progress; 2],
    has_set_out: bool,
    closest: u32,
    door: u32,
    /// Whether they find a way.
    finds_way: bool,
}

const AT_FIRST: Progress = Progress { is_on_way: false, has_arrived: false, distance_left: None };
static ASKED: Mutex<Asked> =
    Mutex::new(Asked { progress: [AT_FIRST; 2], has_set_out: false, closest: 0, door: 0, finds_way: false });
static GOAL: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

mod instead {
    use super::*;

    fn progress() -> Progress {
        let asked = lock(&ASKED);
        asked.progress[usize::from(asked.has_set_out)]
    }
    pub extern "win64" fn is_on_way(_: Object) -> bool {
        progress().is_on_way
    }
    pub extern "win64" fn has_arrived(_: Object) -> bool {
        progress().has_arrived
    }
    pub extern "win64" fn has_way(_: Object) -> bool {
        progress().distance_left.is_some()
    }
    pub extern "win64" fn distance_left(_: Object, distance: &mut f32) {
        *distance = progress().distance_left.unwrap();
    }
    pub extern "win64" fn questions(own: Object, _: Object) -> Object {
        own
    }
    pub extern "win64" fn closest(_: Object, handle: &mut u32, _: Object) -> Object {
        *handle = lock(&ASKED).closest;
        std::ptr::from_mut(handle).expose_provenance()
    }
    /// The door that is found goes into the package.
    pub extern "win64" fn find_door(package: Object, _: Object, _: Object) -> bool {
        let door = lock(&ASKED).door;
        write(package, escape::field::DOOR, door);
        stub::<FIND_DOOR>(0, 0, 0, 0, 0, 0, 0, 0);
        door != 0
    }
    pub extern "win64" fn sets_out<const AT: usize>(person: Object, request: &Object) -> bool {
        lock(&ASKED).has_set_out = true;
        write(*request, 8, read::<u32>(*request, 8) + 1);
        stub::<AT>(person, *request, 0, 0, 0, 0, 0, 0);
        lock(&ASKED).finds_way
    }
    pub extern "win64" fn goes_to(_: Object, position: &[f32; 3]) -> bool {
        *lock(&GOAL) = *position;
        stub::<GO_TO>(0, 0, 0, 0, 0, 0, 0, 0);
        lock(&ASKED).finds_way
    }
    pub extern "win64" fn chat_time(_: Object) -> f32 {
        CHAT_TIME
    }
    pub extern "win64" fn location(_: Object, location: Object, _: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        location
    }
}

fn terror_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    drop(super::stage::stage());
    let class: Object = read(things().objects[PLAYER], 0);
    let more = stubs! {
        0x1_40f5_4700 0x1_40d8_7240 0x1_40f5_4900 0x1_40d9_06e0 0x1_40da_f7e0 0x1_40d8_9c60 0x1_40eb_2e80 0x1_4071_a940
        0x1_40f5_5350 0x1_4047_fc20 0x1_400e_0160 0x1_405f_cf00 0x1_40e2_3070 0x1_4072_70d0 0x1_40e3_bc40
    };
    let special = [
        (IS_ON_WAY, it::is_on_way as *const c_void),
        (IS_WAY_DONE, it::has_arrived as *const c_void),
        (HAS_WAY, it::has_way as *const c_void),
        (0x1_40f5_4a20, it::closest as *const c_void),
        (FIND_DOOR, it::find_door as *const c_void),
        (RETREAT, it::sets_out::<RETREAT> as *const c_void),
        (WALK, it::sets_out::<WALK> as *const c_void),
        (GO_TO, it::goes_to as *const c_void),
        (0x1_40e6_26f0, it::chat_time as *const c_void),
        (0x1_4076_88e0, it::location as *const c_void),
        (read(class, 0x7f0), stub::<FIGHTS> as *const c_void),
    ];
    let others = more_stubs().into_iter().filter(|(at, _)| special.iter().all(|(other, _)| at != other));
    others.chain(more.iter().copied()).chain(special).collect()
}

/// What the person does, for both sides.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Does(Deed),
    RunsAway { distance: f32, radius: f32, lost: bool },
    GoesTo(ReferenceKey),
    GoesThrough(f32),
    FindsDoor,
}

/// Our fugitive, who writes down what they do.
struct Ours {
    did: Vec<Act>,
    asked: Asked,
}

impl Fugitive for Ours {
    fn act(&mut self, deed: Deed) {
        self.did.push(Act::Does(deed));
    }
    fn progress(&mut self) -> Progress {
        self.asked.progress[usize::from(self.asked.has_set_out)]
    }
    fn runs_away(&mut self, distance: f32, radius: f32, lost: bool) -> bool {
        self.asked.has_set_out = true;
        // The game has no distance for a usual way.
        self.did.push(Act::RunsAway { distance: if lost { 0.0 } else { distance }, radius, lost });
        self.asked.finds_way
    }
    fn goes_to(&mut self, refuge: ReferenceKey) -> bool {
        self.did.push(Act::GoesTo(refuge));
        self.asked.finds_way
    }
    fn goes_through(&mut self, _: ReferenceKey, radius: f32) {
        self.did.push(Act::GoesThrough(radius));
    }
    fn finds_door(&mut self) -> Option<ReferenceKey> {
        self.did.push(Act::FindsDoor);
        things().key_of_handle(self.asked.door)
    }
    fn time_to_chat(&mut self) -> f32 {
        CHAT_TIME
    }
}

/// What the game did.
fn what_they_did(refuge: Option<usize>, world: &World) -> Vec<Act> {
    let (mut did, mut is_through_door) = (Vec::new(), false);
    for call in calls() {
        let [_, second, third, ..] = call.arguments;
        did.push(match call.function {
            GO_ON => Act::Does(Deed::GoOn(third as i32)),
            HALT => Act::Does(Deed::Halt),
            PLAY_ACTION => Act::Does(Deed::Cower),
            ANIMATE => {
                assert_eq!(third as u32, 0x81);
                Act::Does(Deed::Run)
            }
            SAY => {
                let [_, _, kind, subtype, whom, ..] = call.arguments;
                assert_eq!((kind as u32, subtype as u32), (3, 0x1d));
                Act::Does(Deed::Say(Remark::Flees, key(things().place_of(whom))))
            }
            FIND_DOOR => Act::FindsDoor,
            TELEPORT => {
                is_through_door = true;
                continue;
            }
            GO_TO => {
                let refuge = refuge.unwrap();
                assert_eq!(vector(*lock(&GOAL)), world.things[refuge].position);
                Act::GoesTo(key(refuge))
            }
            RETREAT => Act::RunsAway { distance: read(second, 0x140), radius: read(second, 0x8c), lost: false },
            WALK if is_through_door => Act::GoesThrough(read(second, 0x8c)),
            WALK => Act::RunsAway { distance: 0.0, radius: read(second, 0x8c), lost: true },
            _ => continue,
        });
    }
    did
}

/// Somebody who flees, for both sides.
struct Scene {
    package: Object,
    escape: Escape,
    terror: Terror,
    asked: Asked,
    refuge: Option<usize>,
    timers: [f32; 2],
}

/// How somebody may be on a way.
fn any_progress(random: &mut Random) -> Progress {
    Progress {
        is_on_way: chance(random, 2),
        has_arrived: chance(random, 2),
        distance_left: one_of(random, &[None, Some(49.0), Some(50.0), Some(75.0), Some(100.0), Some(900.0)]),
    }
}

/// Gives the package of the game what somebody remembers, and the same to ours.
fn set_package(game: &f4_oracle::game::Game, random: &mut Random, world: &World) -> Scene {
    let any = |random: &mut Random, one_in: u32| {
        let place = 1 + random.below(COUNT as u32 - 1) as usize;
        (!world.things[place].is_gone && chance(random, one_in)).then_some(place)
    };
    let handle = |place: Option<usize>| place.map_or(0, |place| things().handles[place]);
    let (target, danger) = (any(random, 1), any(random, 2));
    let refuge = if chance(random, 8) { Some(PLAYER) } else { any(random, 2) };
    let (door, new_door) = (any(random, 4), any(random, 2));
    let distance = one_of(random, &[0, -5, 700]);
    let (package, _, mut escape) = escape::begin(game, PLAYER, distance);
    write(read::<Object>(package, escape::field::TARGET), 8, handle(target));
    (escape.door, escape.refuge) = (door.map(key), refuge.map(key));
    escape.safe_seconds = one_of(random, &[-1.0, 0.0, 0.0, 3.0, 4.9]);
    (escape.finds_own_goal, escape.is_from_fight) = (chance(random, 2), chance(random, 2));
    (escape.has_escaped, escape.knows_danger) = (chance(random, 3), chance(random, 2));
    write(package, escape::field::DOOR, handle(door));
    write(package, escape::field::REFUGE, handle(refuge));
    write(package, escape::field::SAFE_SECONDS, escape.safe_seconds);
    let flags = [escape.finds_own_goal, escape.is_from_fight, escape.has_escaped, escape.knows_danger, escape.rides];
    write(package, escape::field::FLAGS, flags);
    let ends = one_of(random, &[0_u32, 0, 2, 4, 6]);
    write(package, 0x20, ends);
    let other = |place: usize| {
        let thing = &world.things[place];
        Other {
            reference: key(place),
            distance_squared: if thing.is_disabled {
                f32::MAX
            } else {
                thing.position.distance_squared(world.things[ME].position)
            },
            is_absent: thing.is_disabled || place < PEOPLE && thing.life.is_dead(),
        }
    };
    let [refuge_fights, refuge_moves] = [chance(random, 5), !chance(random, 5)];
    let [is_overloaded, is_pointless, attacks] = [12, 6, 2].map(|one_in| chance(random, one_in));
    let [is_stuck, waits, is_busy] = [4, 2, 4].map(|one_in| chance(random, one_in));
    let radius = one_of(random, &[0.0, 200.0, 2000.0]);
    answer(FIGHTS, refuge_fights.into());
    answer(CAN_MOVE, refuge_moves.into());
    answer(IS_OVERLOADED, is_overloaded.into());
    answer(IS_POINTLESS, is_pointless.into());
    answer(ATTACKS_PLAYER, attacks.into());
    answer(HAS_WAY_FAILED, is_stuck.into());
    answer(WAITS_FOR_WAY, waits.into());
    answer(PLACE_RADIUS, radius as usize);
    let is_talking = chance(random, 4);
    answer(IS_CONVERSATION, is_talking.into());
    answer(IS_BUSY_WITH_OTHER, is_busy.into());
    answer(TELEPORT, room(8));
    let is_destroyed = target.is_some_and(|target| {
        let (object, is_destroyed) = (things().objects[target], chance(random, 3));
        let flags: u32 = read(object, 0x10);
        write(object, 0x10, flags & !(1 << 23) | u32::from(is_destroyed) << 23);
        is_destroyed
    });
    let terror = Terror {
        player: key(PLAYER),
        is_overloaded,
        is_over: is_pointless && !attacks,
        target: target.map(other),
        target_is_thing: target.filter(|&target| target >= PEOPLE).map(|_| is_destroyed),
        danger: danger.map(other),
        refuge: refuge.map(|place| (other(place), place < PEOPLE && (refuge_fights || !refuge_moves))),
        place: (!chance(random, 8)).then(|| chance(random, 2)),
        distance: Some(distance as f32),
        radius,
        ends_at_place: ends != 0,
        is_stuck: is_stuck && !waits,
        can_gesture: !is_busy,
        is_player_busy: is_talking,
        seconds: random.between(0.0, 1.0),
    };
    let asked = Asked {
        progress: [any_progress(random), any_progress(random)],
        has_set_out: false,
        closest: handle(danger),
        door: handle(new_door),
        finds_way: !chance(random, 3),
    };
    let timers = [one_of(random, &[-1.0, 0.0, 5.0]), one_of(random, &[-1.0, 0.0, 2.0])];
    Scene { package, escape, terror, asked, refuge, timers }
}

/// Lets the game flee. The room is as the scene says it, and then as it was.
fn flee(game: &f4_oracle::game::Game, me: &Me, scene: &Scene) {
    const FLEE: usize = 0x1_40e5_03b0;
    const CELL: usize = 0xb8;
    let cell: Object = read(me.object, CELL);
    let flags: u8 = read(cell, 0x40);
    write(cell, 0x40, flags & !1 | u8::from(scene.terror.place == Some(true)));
    if scene.terror.place.is_none() {
        write(me.object, CELL, 0_usize);
    }
    call!(game, FLEE, fn(Object, Object), me.process, me.object);
    write(cell, 0x40, flags);
    write(me.object, CELL, cell);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_flee_the_same_in_sight() {
    const DOOR_TIMER: usize = 0x98;
    const CHAT_TIMER: usize = 0x36c;
    const IS_READY: usize = 0x571;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    let (panic, actions) = (Panic::default(), room(0x400));
    let (mut counts, mut cowers) = ([0_usize; 4], 0);
    with_worlds(&terror_stubs(), 40_000, |game, me, random, world| {
        let mut world = world.clone();
        for thing in &mut world.things {
            (thing.is_deleted, thing.room) = (false, 0);
            thing.position *= 0.5;
        }
        let person = &mut world.things[ME];
        (person.life, person.knocked_down) = (LifeState::Alive, KnockedDown::No);
        (person.is_paralyzed, person.is_disabled) = (false, false);
        apply(&world);
        write(me.object, 0x300, me.process);
        let mut scene = set_package(game, random, &world);
        answer(RUNNING_PACKAGE, scene.package);
        answer(own::POSTURE, 0);
        answer(0x1_4006_b2a0, actions);
        write(FRAME_SECONDS, 0, scene.terror.seconds);
        write(me.process, DOOR_TIMER, scene.timers[0]);
        write(me.high, CHAT_TIMER, scene.timers[1]);
        write(me.high, IS_READY, true);
        let questions =
            fake(1, &[(0x18, instead::questions as *const c_void), (0x90, instead::distance_left as *const c_void)]);
        let holder = room(1);
        write(holder, 0, questions);
        answer(MOVER, holder);
        *lock(&ASKED) = scene.asked;
        flee(game, me, &scene);

        let theirs = what_they_did(scene.refuge, &world);
        let mut ours = Ours { did: Vec::new(), asked: scene.asked };
        let about = format!("{:?} {:?} {:?}", scene.escape, scene.terror, scene.asked);
        let [door_timer, chat_timer] = &mut scene.timers;
        scene.escape.flee_in_sight(&scene.terror, [door_timer, chat_timer], &panic, &mut ours);
        assert_eq!(ours.did, theirs, "{about}");
        assert_eq!(scene.escape, escape::theirs(scene.package), "{about}");
        let timers = [read::<f32>(me.process, DOOR_TIMER), read(me.high, CHAT_TIMER)];
        assert_eq!(scene.timers, timers, "{about}");
        for act in &theirs {
            match act {
                Act::RunsAway { .. } => counts[0] += 1,
                Act::GoesTo(_) => counts[1] += 1,
                Act::GoesThrough(_) => counts[2] += 1,
                Act::FindsDoor => counts[3] += 1,
                Act::Does(_) => cowers += usize::from(*act == Act::Does(Deed::Cower)),
            }
        }
        assert!(scene.timers[0] <= TIME_BETWEEN_DOORS);
    });
    assert!(counts.iter().all(|&count| count > 200) && cowers > 1000, "{counts:?} {cowers}");
}
