//! Which of several targets counts, and when the head follows the eyes.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_ai::looking::{Attention, HeadDelay, LookSettings, Reason, Viewer};
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use glam::Vec3;
use proptest::{collection::vec, prelude::*};
use slotmap::SlotMap;

use crate::{Object, set_global};

/// How many things there are to look at.
const THINGS: usize = 5;
/// Where a stand-in for a reference has its handle.
pub const HANDLE: usize = 0x200;
/// Where a reference counts who uses it.
pub const USERS: usize = 0x28;
/// Behind what the game looks at in a reference.
pub const SIZE: usize = 0x480;

/// The address of the first of the references, which lie behind each other. The handle of each is its number, from 1.
pub static REFERENCES: AtomicUsize = AtomicUsize::new(0);

/// Stands in for the function that gives the handle of a reference.
extern "win64" fn handle_of(handle: *mut u32, reference: *const u8) -> *mut u32 {
    // SAFETY: the game gives a place for the handle, and one of the references or nothing.
    unsafe { *handle = if reference.is_null() { 0 } else { reference.add(HANDLE).cast::<u32>().read() } };
    handle
}

/// Stands in for the two functions that find the reference for a handle. They count who uses it, which the game takes
/// back afterwards.
pub extern "win64" fn find(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: the game gives a handle, and a place for the reference.
    unsafe {
        let handle = *handle as usize;
        *found = if handle == 0 { 0 } else { REFERENCES.load(Ordering::Relaxed) + (handle - 1) * SIZE };
        if *found != 0 {
            *((*found + USERS) as *mut u32) += 1;
        }
        *found != 0
    }
}

pub extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `GetLookingAtLocation`, which gives a place of its own.
extern "win64" fn place_of(_this: usize, place: *mut Vec3) -> *mut Vec3 {
    place
}

/// Somebody who looks around in the game.
struct Original<'a> {
    game: &'a Game,
    process: Object,
    near: Object,
    nearer: Object,
    actor: Object,
    things: Object,
    _others: [Object; 3],
}

impl<'a> Original<'a> {
    const TARGETS: usize = 0x234;
    const HAS_TARGET: usize = 0x24c;
    const KEEP: usize = 0x254;
    const FOLLOWED: usize = 0x270;
    const PLACE: usize = 0x408;
    const TURNS: usize = 0x4aa;

    fn new(game: &'a mut Game, viewer: Option<u32>, is_processed: bool) -> Self {
        // SAFETY: the signatures of the originals. `nothing` stands in for the parts of faces and eyes, whose results
        // may be missing.
        unsafe {
            game.replace(0x14000a8a0, handle_of as *const c_void);
            game.replace(0x14000ab60, find as *const c_void);
            game.replace(0x14000ac90, find as *const c_void);
            for address in [0x140e703c0, 0x140e62960, 0x140da4320, 0x1405b5730] {
                game.replace(address, nothing as *const c_void);
            }
        }
        const SOMEBODY: u8 = 0x41;
        const IN_USE: u32 = 5;

        let functions = Object::new(0x800);
        for offset in (0..0x800).step_by(8) {
            functions.set(offset, nothing as *const () as usize);
        }
        functions.set(0x3d8, place_of as *const () as usize);
        let [actor, process, near, nearer, topics] = [SIZE, 0x40, 0x600, 0x600, 0x40].map(Object::new);
        let things = Object::new(SIZE * THINGS);
        for index in 0..THINGS {
            let thing = index * SIZE;
            things.set(thing, functions.address());
            things.set(thing + 0x20, functions.address());
            things.set(thing + 0x1a, SOMEBODY);
            things.set(thing + USERS, IN_USE);
            things.set(thing + HANDLE, index as u32 + 1);
        }
        REFERENCES.store(things.address(), Ordering::Relaxed);

        process.set(8, [near.address(), nearer.address()]);
        nearer.set(0x26c, u32::MAX);
        set_global(game, 0x142d1076c, u32::MAX);
        actor.set(0, functions.address());
        actor.set(USERS, IN_USE);
        actor.set(0x2d0, u32::from(is_processed) << 1);
        actor.set(0x300, process.address());
        // The game asks the player whether they are in third person, and `nothing` says that they are not.
        set_global(game, 0x145aa4388, actor.address());
        set_global(game, 0x1459d6fd0, if viewer.is_some() { actor.address() } else { 0 });
        topics.set(0x14, viewer.unwrap_or_default());
        set_global(game, 0x1458ceb30, topics.address());
        set_global(game, 0x145ac74d0, 0u32);
        let others = [functions, topics, Object::new(0)];
        Self { game, process, near, nearer, actor, things, _others: others }
    }

    fn thing(&self, index: usize) -> usize {
        self.things.address() + index * SIZE
    }

    /// Calls a function of `AIProcess` that takes the actor and something else.
    fn call<T>(&self, address: usize, argument: T) {
        // SAFETY: the signature of the functions below.
        let function: unsafe extern "win64" fn(usize, usize, T) = unsafe { self.game.function(address) };
        // SAFETY: as above.
        unsafe { function(self.process.address(), self.actor.address(), argument) };
    }

    fn ask(&self, address: usize) -> i32 {
        // SAFETY: the functions of `AIProcess` that only ask something, and give a number or a truth value.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize) -> i32>(address)(self.process.address()) }
    }
}

#[derive(Clone, Copy, Debug)]
enum Event {
    LookAt(Reason, usize),
    LookOnlyAt(usize),
    End(Reason),
    EndSlowly(Reason),
    ForgetAll,
    Forget(usize),
    /// What is deleted comes back right after, so that the other things stay as they are.
    Delete(usize),
    Time(f32),
    TurnTo(Vec3),
    Stop,
}

fn event() -> impl Strategy<Value = Event> {
    use Reason::{Action, Combat, Default, Dialogue, Procedure, Script};

    let thing = 0..THINGS;
    // The game has no function to look at somebody because of a fight that anything calls.
    let begun = prop::sample::select(vec![Default, Action, Dialogue, Procedure]);
    let slow = prop::sample::select(vec![Action, Dialogue, Procedure]);
    let ended = prop::sample::select(vec![Default, Action, Combat, Dialogue, Script, Procedure]);
    prop_oneof![
        6 => (begun, thing.clone()).prop_map(|(reason, thing)| Event::LookAt(reason, thing)),
        1 => thing.clone().prop_map(Event::LookOnlyAt),
        3 => ended.prop_map(Event::End),
        3 => slow.prop_map(Event::EndSlowly),
        1 => Just(Event::ForgetAll),
        1 => thing.clone().prop_map(Event::Forget),
        1 => thing.prop_map(Event::Delete),
        6 => (0.0f32..0.3).prop_map(Event::Time),
        6 => prop::array::uniform3(-100.0f32..100.0).prop_map(|place| Event::TurnTo(place.into())),
        1 => Just(Event::Stop),
    ]
}

struct Both<'a> {
    settings: LookSettings,
    viewer: Viewer,
    is_processed: bool,
    keys: Vec<ReferenceKey>,
    attention: Attention,
    head: HeadDelay,
    theirs: Original<'a>,
}

impl Both<'_> {
    fn happen(&mut self, event: Event) {
        let Self { settings, viewer, is_processed, keys, attention, head, theirs } = self;
        let viewer = *viewer;
        let is_new = match event {
            Event::LookAt(reason, thing) => {
                let address = match reason {
                    Reason::Default => 0x140e451f0,
                    Reason::Action => 0x140e45250,
                    Reason::Dialogue => 0x140e45380,
                    Reason::Procedure => 0x140e453e0,
                    Reason::Combat | Reason::Script => unreachable!("the test does not make these"),
                };
                theirs.call(address, theirs.thing(thing));
                attention.look_at(reason, keys[thing], viewer)
            }
            Event::LookOnlyAt(thing) => {
                theirs.call(0x140e452b0, theirs.thing(thing));
                attention.look_only_at(keys[thing], viewer)
            }
            Event::End(reason) => {
                let address = match reason {
                    Reason::Default => 0x140e45440,
                    Reason::Action => 0x140e454a0,
                    Reason::Combat => 0x140e45570,
                    Reason::Dialogue => 0x140e455d0,
                    Reason::Script => 0x140e45500,
                    Reason::Procedure => 0x140e45650,
                };
                theirs.call(address, false);
                attention.end(reason, viewer)
            }
            Event::EndSlowly(reason) => {
                let address = match reason {
                    Reason::Action => 0x140e454a0,
                    Reason::Dialogue => 0x140e455d0,
                    Reason::Procedure => 0x140e45650,
                    _ => unreachable!("the test does not make these"),
                };
                theirs.call(address, true);
                attention.end_slowly(reason, viewer, settings)
            }
            Event::ForgetAll => {
                theirs.call(0x140e457c0, 0usize);
                attention.forget_all(viewer)
            }
            Event::Forget(thing) => {
                theirs.call(0x140e45b70, theirs.thing(thing));
                attention.forget_missing(viewer, |key| key != keys[thing])
            }
            Event::Delete(thing) => {
                const DELETED: u32 = 1 << 5;
                theirs.things.set(thing * SIZE + 0x10, DELETED);
                // SAFETY: the signature of `UpdateHeadTrackTargets`.
                unsafe {
                    let update: unsafe extern "win64" fn(usize, usize, usize, usize) =
                        theirs.game.function(0x140e63060);
                    update(theirs.nearer.address(), theirs.near.address(), theirs.actor.address(), 0);
                }
                theirs.things.set(thing * SIZE + 0x10, 0u32);
                attention.forget_missing(viewer, |key| key != keys[thing])
            }
            Event::Time(seconds) => {
                let keep: f32 = theirs.nearer.get(Original::KEEP);
                theirs.nearer.set(Original::KEEP, keep - seconds);
                // SAFETY: the signature of `PendingHeadTrackQueue::Update`.
                unsafe { theirs.game.function::<unsafe extern "win64" fn(f32)>(0x140e61420)(seconds) };
                attention.pass_time(seconds);
                head.update(seconds, *is_processed);
                false
            }
            Event::TurnTo(place) => {
                theirs.call(0x140e3c550, &raw const place);
                head.turn_to(place, *is_processed);
                false
            }
            Event::Stop => {
                theirs.call(0x140e3c5f0, 0usize);
                head.stop();
                false
            }
        };
        if is_new {
            head.start(settings);
        }
    }

    fn compare(&self) -> Result<(), TestCaseError> {
        let Self { attention, head, theirs, .. } = self;
        let key = |handle: u32| (handle as usize).checked_sub(1).map(|index| self.keys[index]);
        let handles: [u32; 6] = theirs.nearer.get(Original::TARGETS);
        let has_target: [u8; 6] = theirs.nearer.get(Original::HAS_TARGET);
        for (reason, (handle, has_target)) in Reason::ALL.into_iter().zip(handles.into_iter().zip(has_target)) {
            prop_assert_eq!(attention.target_for(reason), key(handle).filter(|_| has_target != 0));
        }
        prop_assert_eq!(attention.followed(), key(theirs.nearer.get(Original::FOLLOWED)));
        let mut target = 0u32;
        // SAFETY: the signature of `GetCurrentHeadTrackTarget`.
        unsafe {
            let function: unsafe extern "win64" fn(usize, &mut u32) -> usize = theirs.game.function(0x140e45d60);
            function(theirs.process.address(), &mut target);
        }
        prop_assert_eq!(attention.target(), key(target));
        let reason = attention.reason().unwrap_or(Reason::Default);
        prop_assert_eq!(reason as i32, theirs.ask(0x140e45df0));
        prop_assert_eq!(attention.can_choose_default(), theirs.ask(0x140e45cc0) as u8 != 0);
        prop_assert_eq!(attention.can_act(), theirs.ask(0x140e45d00) as u8 != 0);

        let turns: bool = theirs.near.get::<u8>(Original::TURNS) != 0;
        prop_assert_eq!(head.place(), turns.then(|| theirs.near.get(Original::PLACE)));
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_target_counts(
        seed: u32,
        // Nobody, if the player is not in first person. Otherwise whom they talk to, and 0 for nobody.
        first_person in prop::option::weighted(0.3, 0..=THINGS as u32),
        is_processed in prop::bool::weighted(0.8),
        events in vec(event(), 1..60),
    ) {
        let mut game = game();
        let settings: LookSettings = game.settings(seed);
        let mut references = SlotMap::with_key();
        let keys: Vec<ReferenceKey> = (0..THINGS).map(|_| references.insert(())).collect();
        let viewer = first_person.map_or(Viewer::Anybody, |partner| Viewer::FirstPerson {
            talks_to: (partner as usize).checked_sub(1).map(|index| keys[index]),
        });
        let theirs = Original::new(&mut game, first_person, is_processed);
        let mut both = Both {
            settings,
            viewer,
            is_processed,
            keys,
            attention: Attention::default(),
            head: HeadDelay::default(),
            theirs,
        };
        for &event in &events {
            both.happen(event);
            both.compare()?;
        }
    }
}
