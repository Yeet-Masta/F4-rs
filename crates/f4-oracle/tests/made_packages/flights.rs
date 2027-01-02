//! People who flee near the player, without being seen.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::packages::{
    made::Safety,
    old::{
        deeds::Deed,
        flee::{Fright, NextSpell, Runaway},
    },
    tree::guard::flee::Panic,
};
use f4_world::ReferenceKey;

use super::{
    beginnings::{more_stubs, with_worlds},
    doings::{GO_ON, IS_WAY_DONE, RETREAT, RUNNING_PACKAGE, SET_OUT, own, vector},
    escape,
    stage::{COUNT, ME, Object, PLAYER, World, call, chance, key, lock, one_of, read, room, things, write},
    stubs::{answer, calls, stub, stubs},
};

const AS_FLIGHT: usize = 0x1_4293_6c62;
const IS_LOADED: usize = 0x1_4007_8300;
const IS_LOADING: usize = 0x1_4007_8320;
const LOAD: usize = 0x1_4007_8140;
const CAST: usize = 0x1_40c6_3050;
const FIND_DOOR: usize = 0x1_40f5_45f0;
const PLACE_RADIUS: usize = 0x1_4071_a940;

/// Whether the person arrived, before and after they set out.
static ARRIVED: Mutex<[bool; 2]> = Mutex::new([false; 2]);
static HAS_SET_OUT: Mutex<bool> = Mutex::new(false);
static CLOSEST: Mutex<u32> = Mutex::new(0);

extern "win64" fn has_arrived(_: Object) -> bool {
    lock(&ARRIVED)[usize::from(*lock(&HAS_SET_OUT))]
}

extern "win64" fn closest(_: Object, handle: &mut u32, _: Object) -> Object {
    *handle = *lock(&CLOSEST);
    std::ptr::from_mut(handle).expose_provenance()
}

extern "win64" fn sets_out(_: Object, _: Object, position: &[f32; 3]) -> bool {
    *lock(&HAS_SET_OUT) = true;
    *lock(&GOAL) = *position;
    stub::<SET_OUT>(0, 0, 0, 0, 0, 0, 0, 0) != 0
}

/// Where the person sets out to.
static GOAL: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

extern "win64" fn runs_away(person: Object, request: &Object) -> usize {
    *lock(&HAS_SET_OUT) = true;
    write(*request, 8, read::<u32>(*request, 8) + 1);
    stub::<RETREAT>(person, *request, 0, 0, 0, 0, 0, 0)
}

/// Our runaway, who writes down what they do.
struct Ours {
    did: Vec<Deed>,
    arrived: [bool; 2],
    has_set_out: bool,
    finds_way: bool,
    goal: Option<ReferenceKey>,
}

impl Runaway for Ours {
    fn act(&mut self, deed: Deed) {
        self.has_set_out |= matches!(deed, Deed::RunAway { .. });
        self.did.push(deed);
    }
    fn has_arrived(&mut self) -> bool {
        self.arrived[usize::from(self.has_set_out)]
    }
    fn sets_out(&mut self, to: ReferenceKey) -> bool {
        (self.has_set_out, self.goal) = (true, Some(to));
        self.finds_way
    }
}

/// What the game did, in our words, and to whom it let the person set out.
fn what_they_did(danger: Option<usize>, refuge: Option<usize>, world: &World) -> (Vec<Deed>, Option<usize>) {
    let (mut did, mut goal) = (Vec::new(), None);
    for call in calls() {
        did.push(match call.function {
            LOAD => Deed::PrepareSpell,
            CAST => Deed::CastSpell,
            GO_ON => Deed::GoOn(call.arguments[2] as i32),
            own::GET_UP => Deed::GetUp,
            FIND_DOOR => {
                assert_eq!(Some(things().place_of(call.arguments[2])), danger);
                Deed::FindDoor
            }
            RETREAT => {
                let request = call.arguments[1];
                Deed::RunAway { distance: read(request, 0x140), radius: read(request, 0x8c) }
            }
            SET_OUT => {
                goal = refuge;
                assert_eq!(vector(*lock(&GOAL)), world.things[refuge.unwrap()].position);
                continue;
            }
            _ => continue,
        });
    }
    (did, goal)
}

fn flight_stubs() -> Vec<(usize, *const c_void)> {
    let more = stubs! {
        0x1_4293_6c62 0x1_4007_8300 0x1_4007_8320 0x1_4007_8140 0x1_4007_8340 0x1_40c6_3050 0x1_40f5_45f0 0x1_4071_a940
        0x1_40f5_4700 0x1_40f5_5350
    };
    let special = [
        (IS_WAY_DONE, has_arrived as *const c_void),
        (0x1_40f5_4a20, closest as *const c_void),
        (SET_OUT, sets_out as *const c_void),
        (RETREAT, runs_away as *const c_void),
    ];
    let others = more_stubs().into_iter().filter(|(at, _)| special.iter().all(|(other, _)| at != other));
    others.chain(more.iter().copied()).chain(special).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn people_flee_the_same_nearby() {
    const FLEE: usize = 0x1_40e7_f1b0;
    const MIDDLE: usize = 8;
    const SPELL: usize = 0x3d0;
    const DOOR_TIMER: usize = 0x98;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    const CELL: usize = 0xb8;
    let (panic, safety) = (Panic::default(), Safety::default());
    let (mut ran, mut safe) = (0, 0);
    with_worlds(&flight_stubs(), 20_000, |game, me, random, world| {
        let mut world = world.clone();
        for thing in &mut world.things {
            (thing.is_disabled, thing.is_deleted, thing.room) = (false, false, 0);
        }
        super::stage::apply(&world);
        write(me.object, 0x300, me.process);
        let any = |random: &mut f4_core::random::Random| {
            let place = 1 + random.below(COUNT as u32 - 1) as usize;
            (!world.things[place].is_gone && !chance(random, 4)).then_some(place)
        };
        let (package, _, mut ours) = escape::begin(game, PLAYER, 300);
        let (danger, refuge) = (any(random), any(random).filter(|_| chance(random, 2)));
        let has_target = !chance(random, 8);
        if !has_target {
            write(read::<Object>(package, escape::field::TARGET), 8, 0_u32);
        }
        ours.refuge = refuge.map(key);
        write(package, escape::field::REFUGE, refuge.map_or(0, |place| things().handles[place]));
        ours.safe_seconds = one_of(random, &[-1.0, 0.0, 3.0, 30.0, 31.0]);
        write(package, escape::field::SAFE_SECONDS, ours.safe_seconds);
        let spell = one_of(
            random,
            &[
                NextSpell::None,
                NextSpell::None,
                NextSpell::None,
                NextSpell::Unprepared,
                NextSpell::Loading,
                NextSpell::Ready,
            ],
        );
        let middle = room(0x100);
        write(middle, SPELL, if spell == NextSpell::None { 0 } else { room(1) });
        write(me.process, MIDDLE, middle);
        let fright = Fright {
            spell,
            has_target,
            danger: danger.map(|place| world.things[place].position.distance_squared(world.things[ME].position)),
            is_resting: chance(random, 6),
            place: (!chance(random, 8)).then(|| chance(random, 2)),
            radius: one_of(random, &[0.0, 300.0]),
            seconds: random.between(0.0, 1.0),
        };
        let mut door_timer = one_of(random, &[-1.0, 0.0, 5.0]);
        write(me.process, DOOR_TIMER, door_timer);
        write(FRAME_SECONDS, 0, fright.seconds);
        let (arrived, finds_way) = ([chance(random, 2), chance(random, 3)], chance(random, 2));
        (*lock(&ARRIVED), *lock(&HAS_SET_OUT)) = (arrived, false);
        *lock(&CLOSEST) = danger.map_or(0, |place| things().handles[place]);
        answer(RUNNING_PACKAGE, package);
        answer(AS_FLIGHT, package);
        answer(IS_LOADED, (spell == NextSpell::Ready).into());
        answer(IS_LOADING, (spell == NextSpell::Loading).into());
        answer(own::CASTER, room(1));
        answer(own::POSTURE, if fright.is_resting { one_of(random, &[3, 7]) } else { one_of(random, &[0, 1, 4]) });
        answer(PLACE_RADIUS, fright.radius as usize);
        answer(SET_OUT, finds_way.into());
        let cell: Object = read(me.object, CELL);
        let flags: u8 = read(cell, 0x40);
        write(cell, 0x40, flags & !1 | u8::from(fright.place == Some(true)));
        if fright.place.is_none() {
            write(me.object, CELL, 0_usize);
        }
        call!(game, FLEE, fn(Object, Object), me.process, me.object);
        write(cell, 0x40, flags);
        write(me.object, CELL, cell);

        let (theirs, goal) = what_they_did(danger, refuge, &world);
        let mut runaway = Ours { did: Vec::new(), arrived, has_set_out: false, finds_way, goal: None };
        ours.flee_near(&fright, &mut door_timer, &panic, &safety, &mut runaway);
        assert_eq!(runaway.did, theirs, "{fright:?} {arrived:?}");
        assert_eq!(runaway.goal, goal.map(key), "{fright:?}");
        if !has_target {
            return;
        }
        assert_eq!(ours, escape::theirs(package), "{fright:?} {arrived:?}");
        assert_eq!(door_timer, read::<f32>(me.process, DOOR_TIMER), "{fright:?} {arrived:?}");
        ran += usize::from(theirs.contains(&Deed::FindDoor));
        safe += usize::from(theirs.contains(&Deed::GoOn(1)));
    });
    assert!(ran > 500 && safe > 500, "{ran} {safe}");
}
