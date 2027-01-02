//! To lock and unlock doors.

use std::ffi::c_void;

use f4_ai::packages::{
    inputs::Value,
    places::Area,
    tree::{
        Outcome,
        use_object::doors::{DoorRound, Doorkeeper, Guest, LastLook, Notice, Order, Room},
    },
};
use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::stage::{
    Choose, Did, LAST, ME, Ours, TestArea, Theirs, Thing, area_number, area_of, class, game_with_stage, given, inputs,
    is_outdoors, key, number, number_of, our_area, read, room, same_bytes, take_theirs, theirs, write,
};

const LOCK: usize = 0x1_406e_8480;
const UNLOCK: usize = 0x1_406e_8710;
const LOAD: usize = 0x1_406e_8d70;
const SAVE: usize = 0x1_406e_8c80;
const INIT_LOCK: usize = 0x1_406e_8400;
const INIT_UNLOCK: usize = 0x1_406e_86e0;

/// What the game calls for each door of the room to lock it.
const LOCK_DOOR: usize = 0x1_40e2_8030;

/// Where somebody begins who locks doors.
const FIRST_AREA: usize = 0x1_406e_8370;

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_406e_93f0, for_each_known as _),
        (0x1_40f5_d620, notice as _),
        (0x1_40d8_9d90, is_out_cold as _),
        (0x1_403a_f7b0, owns_room as _),
        (0x1_40e9_9520, does_player_sleep as _),
        (0x1_403b_55f0, warn_all as _),
        (0x1_40d8_1840, warn_to_leave as _),
    ]
}

/// Stands for the loop over all whom an actor knows, and lets the game look at each.
unsafe extern "win64" fn for_each_known(_: usize, functor: usize) {
    const LOOK: usize = 0x1_406e_9810;
    const GOES_ON: u32 = 1;
    for who in theirs(|stage| stage.things.keys().copied().collect::<Vec<_>>()) {
        let knowledge = room(0x20);
        let pointer = room(8);
        // SAFETY: knowledge has its target there. The signature is that of the original, which is not replaced.
        unsafe {
            write(knowledge, 0x14, who);
            write(pointer, 0, knowledge);
            let look = std::mem::transmute::<usize, unsafe extern "win64" fn(usize, u32, usize) -> u32>(LOOK);
            if look(functor, who, pointer) != GOES_ON {
                break;
            }
        }
    }
}

/// Stands for `ActorKnowledge::RequestDetectionState`.
unsafe extern "win64" fn notice(knowledge: usize, _: u32) -> usize {
    // SAFETY: it is that from above.
    let who: u32 = unsafe { read(knowledge, 0x14) };
    let Some((levels, could_be_seen, at)) = theirs(|stage| stage.things[&who].notice) else { return 0 };
    let state = room(0x60);
    // SAFETY: the state has all of this there.
    unsafe {
        write(state, 0x4c, levels);
        write(state, 0x50, u32::from(could_be_seen) << 3);
        write(state, 0x44, at);
    }
    state
}

unsafe extern "win64" fn is_out_cold(who: usize) -> bool {
    theirs(|stage| stage.things[&number_of(who)].is_out_cold)
}

unsafe extern "win64" fn owns_room(_: usize, who: usize) -> bool {
    theirs(|stage| stage.things[&number_of(who)].owns_room)
}

unsafe extern "win64" fn does_player_sleep(_: usize) -> bool {
    theirs(|stage| stage.player_sleeps)
}

/// Notes what the game does with each door of a room, by the function that it calls for it.
pub fn for_each_door(middle: usize, action: usize) {
    let did = Did::TurnLocks { area: area_of(middle) as u32, locks: action == LOCK_DOOR };
    theirs(|stage| stage.did.push(did));
}

unsafe extern "win64" fn warn_all(_: usize, warns: bool) {
    assert!(warns);
}

unsafe extern "win64" fn warn_to_leave(_: usize, who: usize, _: usize) {
    theirs(|stage| {
        let Some(Did::TurnLocks { area, .. }) = stage.did.last().copied() else { panic!() };
        stage.did.push(Did::WarnToLeave { who: number_of(who), area });
    });
}

const WARNS_TO_LEAVE: u16 = 1 << 9;
const IS_PUBLIC: u16 = 1 << 5;
/// The player.
const PLAYER: u32 = 2;

impl Doorkeeper for Ours {
    fn room(&self, area: &Area) -> Option<Room> {
        let (flags, loading) = self.stage.room;
        (!is_outdoors(area_number(area))).then_some(Room {
            is_changing: (1..4).contains(&loading),
            is_public: flags & IS_PUBLIC != 0,
            warns_to_leave: flags & WARNS_TO_LEAVE != 0,
        })
    }
    fn known_people(&self) -> Vec<ReferenceKey> {
        self.stage.things.keys().map(|&number| key(number)).filter(|&who| who != key(ME)).collect()
    }
    fn guest(&self, who: ReferenceKey) -> Option<Guest> {
        let thing = self.stage.things[&number(who)];
        let is_helpless = thing.is_dead || thing.is_out_cold || thing.is_paralyzed || matches!(thing.life, 1 | 3);
        (thing.is_in_room == self.stage.things[&ME].is_in_room).then_some(Guest {
            is_helpless,
            owns_room: thing.owns_room,
            is_sleeping_player: number(who) == PLAYER && self.stage.player_sleeps,
        })
    }
    fn notice(&mut self, who: ReferenceKey) -> Option<Notice> {
        let (levels, could_be_seen, at) = self.stage.things[&number(who)].notice?;
        let is_noticed = could_be_seen || levels.iter().any(|&level| level > 0);
        Some(Notice { is_noticed, seconds_ago: self.stage.now - at })
    }
    fn would_fight_back(&self, who: ReferenceKey) -> bool {
        self.stage.things[&number(who)].fights_back
    }
    fn turn_locks(&mut self, area: &Area, locks: bool) {
        self.did(Did::TurnLocks { area: area_number(area), locks });
    }
    fn warn_to_leave(&mut self, who: ReferenceKey, area: &Area) {
        self.did(Did::WarnToLeave { who: number(who), area: area_number(area) });
    }
}

#[test]
#[ignore = "needs private/kit"]
fn doors_are_locked_alike() {
    let game = game_with_stage();
    let [mut warned, mut locked] = [0; 2];
    for seed in 1..4000 {
        let settings: LastLook = game.settings(seed);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let locks = !random.one_in(4);
        // The game makes its own state for the procedure, and we look at how it begins.
        let procedure_class = class(&[(0x48, if locks { INIT_LOCK } else { INIT_UNLOCK } as *const c_void)]);
        let state = room(0x20);
        let mut round = DoorRound::default();
        // SAFETY: the signature is that of the original constructor, and there is so much room.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_406e_8960)(state);
            assert_eq!([round.locks, round.is_done, round.warns], read::<[bool; 3]>(state, 0x10));
        }
        let theirs = Theirs::new(state, &[0]);
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(theirs.procedure, 0, procedure_class) };
        let values = inputs([(1, random.maybe(|random| Value::Bool(!random.one_in(4))))]);
        theirs.set_inputs(&values);
        let order = if locks { Order::lock(given(&values)) } else { Order::Unlock };
        for frame in 0..6 {
            let stage = &mut ours.stage;
            stage.now = random.between(0.0, 30.0);
            stage.level = if random.one_in(6) { random.below(4) as u8 } else { 0 };
            stage.player_sleeps = random.one_in(4);
            let flags = (u16::from(random.one_in(8)) * WARNS_TO_LEAVE) | (u16::from(random.one_in(8)) * IS_PUBLIC);
            stage.room = (flags, if random.one_in(5) { random.below(8) as u8 } else { 7 });
            stage.things.clear();
            for number in 1..=LAST {
                if number != ME && random.one_in(3) {
                    continue;
                }
                let thing = Thing {
                    is_dead: random.one_in(9),
                    is_out_cold: random.one_in(9),
                    is_paralyzed: random.one_in(9),
                    life: if random.one_in(3) { random.below(9) } else { 0 },
                    is_in_room: number == ME || !random.one_in(4),
                    owns_room: random.one_in(5),
                    notice: (!random.one_in(12)).then(|| {
                        let levels = [(); 2].map(|()| if random.one_in(5) { 40 } else { -3 });
                        (levels, random.one_in(6), stage.now - random.between(0.0, 12.0))
                    }),
                    is_enemy: random.one_in(3),
                    fights_back: random.one_in(3),
                    ..Thing::default()
                };
                stage.things.insert(number, thing);
            }
            if stage.area.is_none() || random.one_in(5) {
                stage.area = random
                    .maybe(|random| TestArea { number: random.index_between(1, 60), is_valid: !random.one_in(5) });
            }

            // Only those who lock doors have a place where they begin.
            let begins = locks && frame == 0 && random.one_in(3);
            let first = begins.then(|| theirs.first_area(&game, FIRST_AREA, &ours.stage));
            if let Some(theirs) = first {
                let ours = round.first_area(order, &ours);
                assert_eq!(ours.as_ref().map_or(0, area_number), area_of(theirs) as u32, "seed {seed}");
            }
            let their_outcome = theirs.go_on(&game, if locks { LOCK } else { UNLOCK }, &ours.stage, 0.1);
            // A place can be gone later, which both sides see.
            if let (Some(area), Some(known)) = (&mut round.area, ours.stage.area) {
                if area_number(area) != known.number {
                    *area = our_area(TestArea { number: area_number(area), is_valid: false });
                } else {
                    *area = our_area(known);
                }
            } else if round.area.is_some() {
                round.area = round.area.map(|area| our_area(TestArea { number: area_number(&area), is_valid: false }));
            }
            let outcome = round.go_on(order, &settings, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            assert_eq!(did, take_theirs(), "seed {seed}, frame {frame}, {order:?}");
            assert_eq!(outcome, their_outcome, "seed {seed}, frame {frame}, {order:?}");
            // SAFETY: the state has its area and its flags there.
            let (area, flags): (usize, [bool; 3]) = unsafe { (read(state, 8), read(state, 0x10)) };
            assert_eq!(round.area.as_ref().map_or(0, area_number), area_of(area) as u32, "seed {seed}, frame {frame}");
            assert_eq!([round.locks, round.is_done, round.warns], flags, "seed {seed}, frame {frame}");
            warned += did.iter().filter(|did| matches!(did, Did::WarnToLeave { .. })).count();
            locked += did.iter().filter(|did| matches!(did, Did::TurnLocks { locks: true, .. })).count();
            if outcome == Outcome::Succeeded {
                break;
            }
        }
    }
    assert!(warned > 300 && locked > 300, "{warned} {locked}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_doors() {
    let mut game = game_with_stage();
    for case in 0..8 {
        let area = (case & 4 != 0).then(|| {
            let Area::Fixed(fixed) = our_area(TestArea { number: 5, is_valid: false }) else { unreachable!() };
            Area::Fixed(fixed)
        });
        let round = DoorRound { area, locks: case & 1 != 0, is_done: case & 2 != 0, warns: true };
        let state = same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| round.save(world, writer),
            |reader, world| DoorRound::load(world, reader),
            |loaded| assert_eq!(*loaded, round),
        );
        // SAFETY: the state has its flags there.
        assert_eq!(unsafe { read::<[bool; 2]>(state, 0x10) }, [round.locks, round.is_done]);
    }
}
