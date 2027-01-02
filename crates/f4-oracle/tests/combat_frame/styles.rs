//! Another way to fight, a way to walk, and somebody who comes near the player.

use std::{
    ffi::{CString, c_void},
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::{
    controller::{Entry, FightSettings, Fighter, GroupId, Stance, StyleTraits, Turning},
    events::{Event, EventKind, Listener, PathState},
};
use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, combat::CombatStyle};
use f4_oracle::game::{Game, game};
use f4_world::time::{Clock, TimeStamp};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    fighter::{Mock, Script, actor, script},
    saves::cases,
    stage::{Actor, Object, replaced, set_time},
};

/// The trees whose names matter here.
const TREES: [&str; 3] = ["CloseMovement", "FlankingMovement", "ChargingMovement"];

/// What the game's functions find: the style of the fighter, names, and trees. Then what they did.
#[derive(Default)]
struct Found {
    style: usize,
    names: [usize; 3],
    trees: [usize; 3],
    done: Vec<String>,
}

static FOUND: Mutex<Found> = Mutex::new(Found { style: 0, names: [0; 3], trees: [0; 3], done: Vec::new() });

fn found<R>(action: impl FnOnce(&mut Found) -> R) -> R {
    action(&mut FOUND.lock().unwrap_or_else(PoisonError::into_inner))
}

extern "win64" fn style() -> usize {
    found(|found| found.style)
}
unsafe extern "win64" fn tree_by_name(_trees: usize, name: *const usize) -> usize {
    // SAFETY: the game gives a name.
    let name = unsafe { *name };
    found(|found| found.trees[found.names.iter().position(|&known| known == name).unwrap()])
}
/// The first node of each tree is its number here.
extern "win64" fn abort_tree(_machine: usize, root: usize) {
    found(|found| found.done.push(format!("abort {}", TREES[root].to_lowercase())));
}
extern "win64" fn follow_path() {
    found(|found| found.done.push("follow path".to_owned()));
}
extern "win64" fn update_stance() {
    found(|found| found.done.push("update stance".to_owned()));
}
extern "win64" fn nothing() {}
extern "win64" fn turn_to(_queue: usize, _actor: usize, _cell: usize, _place: usize, heading: f32) {
    found(|found| found.done.push(format!("{heading}")));
}
extern "win64" fn level() -> u32 {
    0
}

/// An interned text of the game, which stays.
fn name(game: &Game, text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let name = Box::leak(Box::new(0_usize));
    // SAFETY: the constructor of `BSFixedString`.
    unsafe { game.function::<unsafe extern "win64" fn(*mut usize, *const i8)>(0x1_41b4_1d40)(name, text.as_ptr()) };
    *name
}

fn fighter(clock: Clock) -> Fighter {
    let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
    Fighter::new(actor(0), GroupId(1), entry, &FightSettings::default(), &mut Random::new(1), clock)
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn styles_change_trees(styles in prop::collection::vec((0_u32..3, 0_u32..16), 1..12)) {
        type Update = unsafe extern "win64" fn(usize);
        type Tree = unsafe extern "win64" fn(usize, &usize) -> usize;
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;

        let mut game = game();
        let clock = set_time(&game, 1.0);
        let names = TREES.map(|tree| name(&game, tree));
        let trees: Vec<_> = (0..3_usize)
            .map(|index| {
                let mut tree = Object::new(0x20);
                tree.set(0x10, index);
                tree
            })
            .collect();
        found(|found| (found.names, found.trees) = (names, [0, 1, 2].map(|index| trees[index].address())));
        let person = Actor::new(&game, 1);
        let (mut controller, inventory) = (Object::new(0x190), Object::new(0x200));
        controller.set(0x50, inventory.address());
        controller.set(0x60, 1_usize);
        controller.set(0x68, person.handle());
        controller.set(0x140 + 0x18, END);
        // Each style has the same flags for good.
        let mut kinds: [Object; 3] = [(); 3].map(|()| Object::new(0x100));
        let mut flags = [None; 3];
        let mut ours = fighter(clock);
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [
            (0x1_40df_cb30, style as *const c_void), (0x1_410c_a080, tree_by_name as _),
            (0x1_410b_fbb0, abort_tree as _),
        ];
        for (kind, new_flags) in styles {
            let bits = *flags[kind as usize].get_or_insert(new_flags);
            kinds[kind as usize].set(0xe0, bits);
            found(|found| found.style = kinds[kind as usize].address());
            // SAFETY: UpdateCurrentCombatStyle and GetBehaviorTree.
            let tree = unsafe {
                replaced(&mut game, &stand_ins, || {
                    let game = &*pointer;
                    game.function::<Update>(0x1_4089_ea60)(controller.address());
                    game.function::<Tree>(0x1_408a_2410)(controller.address(), &names[0])
                })
            };
            script(|script| script.log.clear());
            let record = CombatStyle { flags: bits, ..CombatStyle::default() };
            ours.change_style(Link::new(FormId(kind + 1)), StyleTraits::from(&record), &mut Mock);
            let log = script(|script| std::mem::take(&mut script.log)).to_lowercase();
            let aborted: Vec<_> = log.lines().filter(|line| line.starts_with("abort")).map(str::to_owned).collect();
            prop_assert_eq!(aborted, found(|found| std::mem::take(&mut found.done)));
            let close = Name::new(TREES[0]);
            let expected = trees.iter().position(|it| it.address() == tree).unwrap();
            prop_assert_eq!(ours.own_tree(close).unwrap_or(close), Name::new(TREES[expected]));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn fighters_hear_of_ways(from in 0_u32..10, to in 0_u32..10) {
        type Hear = unsafe extern "win64" fn(&(usize, u32), *const c_void);
        #[repr(C)]
        struct Change(usize, usize, u32, u32);
        const STATES: [PathState; 10] = [
            PathState::None, PathState::Building, PathState::Following, PathState::Retrying, PathState::Paused,
            PathState::Completed, PathState::Failed, PathState::Queued, PathState::Built, PathState::Requeuing,
        ];

        let mut game = game();
        let clock = set_time(&game, 4.0);
        let (mut controller, state) = (Object::new(0x190), Object::new(0xc0));
        controller.set(0x48, state.address());
        let listener = (controller.address(), u32::MAX);
        let change = Change(0, 0, from, to);
        let pointer = ptr::from_ref(&*game);
        found(|found| found.done.clear());
        // `CombatPathUtilities::StartFollowingPath`.
        let stand_ins = [(0x1_411f_8bf0, follow_path as *const c_void), (0x1_4089_ed70, update_stance as _)];
        // SAFETY: what the controller does with both events.
        unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<Hear>(0x1_408a_4450)(&listener, ptr::from_ref(&change).cast());
                (*pointer).function::<Hear>(0x1_408a_4420)(&listener, ptr::null());
            });
        }
        let follows = found(|found| std::mem::take(&mut found.done)) == ["follow path", "update stance"];

        let mut ours = fighter(clock);
        prop_assert!(ours.listeners.listens(EventKind::PathChanged, Listener::Fighter));
        script(|script| *script = Script::default());
        ours.stances.wanted = Stance::Crouched;
        let event = Event::PathChanged { actor: actor(0), from: STATES[from as usize], to: STATES[to as usize] };
        ours.tell(&event, &mut Mock, clock);
        ours.tell(&Event::PathStarted(actor(0)), &mut Mock, clock);
        let log = script(|script| std::mem::take(&mut script.log));
        prop_assert_eq!([log.contains("follow path"), log.contains("crouch")], [follows; 2], "{}", log);
        prop_assert_eq!(ours.state.past.path_started_at, TimeStamp::from_now(state.get(0x68), Clock::default()));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn who_comes_near_turns_to_the_target(seed: u32, was_near: bool, is_near: bool, has_target: bool) {
        type Change = unsafe extern "win64" fn(usize, u32, u32);

        let mut game = game();
        let clock = set_time(&game, 4.0);
        let settings: Turning = game.settings(0);
        let mut random = Random::new(seed);
        let mut people = [1, 2].map(|index| Actor::new(&game, index));
        let mut place = || Vec3::from_array([(); 3].map(|()| if random.below(4) == 0 { 0.0 } else { random.between(-130.0, 130.0) }));
        let places = [place(), place()];
        people.iter_mut().zip(places).for_each(|(person, place)| person.place(place));
        let (mut controller, state) = (Object::new(0x190), Object::new(0xc0));
        controller.set(0x48, state.address());
        controller.set(0x68, [1_u32, if has_target { 2 } else { 0 }]);
        let pointer = ptr::from_ref(&*game);
        found(|found| found.done.clear());
        let stand_ins = [
            (0x1_4102_ef00, nothing as *const c_void), (0x1_410b_fa50, nothing as _), (0x1_408a_2680, nothing as _),
            (0x1_40db_8920, level as _), (0x1_40d5_b990, turn_to as _),
        ];
        // SAFETY: ChangeProcessLevel, whose levels are 0 for near and higher ones for far.
        unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<Change>(0x1_4089_d760)(controller.address(), u32::from(!was_near), u32::from(!is_near));
            });
        }
        let turned = found(|found| std::mem::take(&mut found.done));
        let offset = has_target.then(|| places[1] - places[0]);
        let ours = fighter(clock).change_distance(was_near, is_near, offset, &mut Mock, &settings);
        prop_assert_eq!(ours.is_some(), !turned.is_empty(), "{:?}", offset);
    }
}
