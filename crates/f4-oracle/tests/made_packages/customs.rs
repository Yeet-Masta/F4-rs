//! People who do a package with steps of its own.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::packages::old::{
    custom::{Progress, Recheck, Situation, Stepper, do_steps},
    deeds::Deed,
};

use super::{
    beginnings::{more_stubs, with_worlds},
    doings::GO_ON,
    followers::PLAYER_PERSON,
    stage::{Object, PLAYER, call, chance, lock, one_of, read, room, things, write},
    stubs::{answer, calls, fake, stub, stubs},
};

const PACKAGE_DATA: usize = 0x1_40e7_2d30;
const STEPS: usize = 0x1_4071_a080;
const IS_DAILY: usize = 0x1_4071_7cc0;
const REMEMBER_DAY: usize = 0x1_40da_6e10;
const STOP_KIND: usize = 0x1_4079_8c50;
const TURN_KIND: usize = 0x1_4079_8180;
const WAY_KIND: usize = 0x1_5000_0010;
const PACE: f32 = 0.625;

/// What the steps give back, and with what they were asked to go on.
static PROGRESS: Mutex<Progress> = Mutex::new(Progress { is_done: false, passes_goal: false });
static ASKED: Mutex<Option<[bool; 2]>> = Mutex::new(None);
/// What the person does after the steps, if that is something else.
static CHANGES: Mutex<bool> = Mutex::new(false);

extern "win64" fn go_on(
    _: Object,
    _: Object,
    _: Object,
    visitor: Object,
    _: f32,
    checks: bool,
    ends: bool,
    _: bool,
) -> bool {
    *lock(&ASKED) = Some([checks, ends]);
    write(visitor, 8, lock(&PROGRESS).passes_goal);
    if *lock(&CHANGES) {
        answer(PACKAGE_DATA, room(8));
    }
    lock(&PROGRESS).is_done
}

extern "win64" fn nobody(_: Object, person: &mut Object) -> bool {
    *person = 0;
    false
}

extern "win64" fn pace(_: Object, _: bool, _: bool) -> f32 {
    PACE
}

/// Our person, who writes down what they do.
struct Ours {
    did: Vec<Deed>,
    asked: Option<bool>,
    progress: Progress,
    is_on_way: bool,
    has_same_package: bool,
}

impl Stepper for Ours {
    fn go_on(&mut self, checks: bool) -> Progress {
        self.asked = Some(checks);
        self.progress
    }
    fn is_on_way(&self) -> bool {
        self.is_on_way
    }
    fn has_same_package(&self) -> bool {
        self.has_same_package
    }
    fn act(&mut self, deed: Deed) {
        self.did.push(deed);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_do_steps_the_same() {
    const DO_STEPS: usize = 0x1_40e3_07b0;
    const UNTIL_CHECK: usize = 0x380;
    const IS_BEING_PLACED: usize = 0xe6;
    const ALWAYS_CHECKS: usize = 0x3a;
    const IS_AWAY: usize = 0xdfc;
    const PACE_AT_GOAL: usize = 0x90;
    const DURATION: usize = 0x58;
    let recheck = Recheck::default();
    let more = stubs! {
        0x1_40e7_2d30 0x1_4071_a080 0x1_4071_7cc0 0x1_40da_6e10 0x1_4079_8c50 0x1_4079_8180 0x1_40d1_dac0
    };
    let special = [
        (0x1_40e2_8af0, go_on as *const c_void),
        (0x1_40e0_f810, nobody as *const c_void),
        (0x1_40d8_72f0, pace as *const c_void),
    ];
    let stubs: Vec<_> = more_stubs().into_iter().chain(more.iter().copied()).chain(special).collect();
    let (mut ended, mut passed) = (0, 0);
    with_worlds(&stubs, 20_000, |game, me, random, _| {
        write(PLAYER_PERSON, 0, things().objects[PLAYER]);
        let mut one_in = |count| chance(random, count);
        let situation = Situation {
            is_new: one_in(5),
            ends: one_in(4),
            is_player_away: one_in(5),
            always_checks: one_in(4),
            is_being_placed: one_in(6),
            is_daily: one_in(3),
        };
        let progress = Progress { is_done: !one_in(3), passes_goal: one_in(2) };
        let (changes, has_duration, has_way) = (one_in(5), one_in(2), !one_in(4));
        let way_kind = one_of(random, &[7_usize, 7, 8, 9]);
        let mut until_check = one_of(random, &[-0.5, 0.0, 0.5, 2.0]);

        // Whoever does it once a day at an hour with an end is like somebody who does it always.
        let is_once = situation.is_daily || has_duration && one_of(random, &[false, true]);
        let package = room(0x20);
        write(package, DURATION, u32::from(has_duration && !situation.is_daily));
        let data = room(8);
        write(data, 8, package);
        write(me.process, 0x20, package);
        write(me.process, IS_BEING_PLACED, situation.is_being_placed);
        write(me.high, UNTIL_CHECK, until_check);
        let steps = room(8);
        write(steps, ALWAYS_CHECKS, situation.always_checks);
        let travels = one_of(random, &[0x1000_0000_u32, 8]);
        write(things().objects[PLAYER], IS_AWAY, if situation.is_player_away { travels } else { 0 });
        let way = fake(0x20, &[(8, stub::<WAY_KIND> as *const c_void)]);
        write(way, 8, 1_u32);
        *lock(&super::doings::instead::WAY) = has_way.then_some(way);
        (*lock(&PROGRESS), *lock(&CHANGES), *lock(&ASKED)) = (progress, changes, None);
        answer(PACKAGE_DATA, data);
        answer(STEPS, steps);
        answer(IS_DAILY, is_once.into());
        answer(WAY_KIND, way_kind);
        answer(STOP_KIND, 8);
        answer(TURN_KIND, 9);
        call!(
            game,
            DO_STEPS,
            fn(Object, Object, bool, bool, f32),
            me.process,
            me.object,
            situation.is_new,
            situation.ends,
            0.5
        );
        write(things().objects[PLAYER], IS_AWAY, 0_u32);

        let mut theirs = Vec::new();
        if has_way && read::<f32>(way, PACE_AT_GOAL) == PACE {
            theirs.push(Deed::PassGoal);
        }
        theirs.extend(calls().iter().filter_map(|call| match call.function {
            REMEMBER_DAY => Some(Deed::RememberDay),
            GO_ON => Some(Deed::GoOn(call.arguments[2] as i32)),
            _ => None,
        }));
        let mut ours = Ours {
            did: Vec::new(),
            asked: None,
            progress,
            is_on_way: has_way && way_kind == 7,
            has_same_package: !changes,
        };
        do_steps(&situation, &mut until_check, &recheck, &mut ours);
        assert_eq!(ours.did, theirs, "{situation:?} {progress:?}");
        assert_eq!(ours.asked.map(|checks| [checks, situation.ends]), *lock(&ASKED), "{situation:?}");
        assert_eq!(until_check, read::<f32>(me.high, UNTIL_CHECK), "{situation:?}");
        ended += usize::from(theirs.contains(&Deed::RememberDay));
        passed += usize::from(theirs.contains(&Deed::PassGoal));
    });
    assert!(ended > 500 && passed > 1000, "{ended} {passed}");
}
