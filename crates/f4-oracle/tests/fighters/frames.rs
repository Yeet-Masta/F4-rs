//! What somebody who fights does in a frame, and what a package changes about it.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::combat::fighter::{Course, Presence};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_world::ActorKey;
use slotmap::KeyData;

use super::{
    enmity::cases,
    entries::{Functions, with_stand_ins},
    town::{Object, call, read, write, zeroed},
};

/// What the game did, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    ChoseTarget,
    AskedWhetherOver,
    GotUp,
    Updated { is_near: bool },
    Ended,
    Styled,
    Active(bool),
}

#[derive(Default)]
struct Stage {
    presence: Option<Presence>,
    is_over: bool,
    ignores_combat: bool,
    is_searching: bool,
    notes: Vec<Note>,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(action)
}

fn note(note: Note) {
    stage(|stage| stage.notes.push(note));
}

fn presence() -> Presence {
    stage(|stage| stage.presence.expect("how somebody is"))
}

extern "win64" fn is_dead(_: Object, counts_down: bool) -> bool {
    assert!(counts_down);
    presence().is_dead
}
extern "win64" fn is_in_combat(_: Object) -> bool {
    presence().is_in_combat
}
extern "win64" fn get_up(_: Object) {
    note(Note::GotUp);
}
/// Who is ridden at all. That they do not fight then is the next question.
extern "win64" fn is_ridden(_: Object) -> bool {
    presence().is_only_ridden
}
extern "win64" fn no(_: Object) -> bool {
    false
}
extern "win64" fn nothing(_: Object) {}
extern "win64" fn update_target(_: Object) {
    note(Note::ChoseTarget);
}
extern "win64" fn should_stop(_: Object) -> bool {
    note(Note::AskedWhetherOver);
    stage(|stage| stage.is_over)
}
extern "win64" fn ignores_combat(_: Object) -> bool {
    stage(|stage| stage.ignores_combat)
}
extern "win64" fn is_seated(_: Object, _: bool) -> bool {
    presence().is_seated
}
extern "win64" fn level(_: Object) -> i32 {
    if presence().is_near { 0 } else { 2 }
}
extern "win64" fn update(_: Object) {
    note(Note::Updated { is_near: true });
}
extern "win64" fn update_far(_: Object) {
    note(Note::Updated { is_near: false });
}
extern "win64" fn end(_: Object, _: Object) {
    note(Note::Ended);
}
extern "win64" fn is_searching(_: Object) -> bool {
    stage(|stage| stage.is_searching)
}
extern "win64" fn choose_style(_: Object) {
    note(Note::Styled);
}
extern "win64" fn set_inactive(controller: Object, is_inactive: bool) {
    note(Note::Active(!is_inactive));
    write(controller, controller::IS_INACTIVE, is_inactive);
}

/// Where the game has what is asked about here.
mod actor {
    pub const FLAGS: usize = 0x10;
    pub const LIFE: usize = 0x130;
    pub const MARKS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const CONTROLLER: usize = 0x328;
    pub const SHOWN_TARGET: usize = 0x380;
    /// It has a number too, which a cached actor does not need.
    pub const SIZE: usize = 0x1000;
    pub const IS_DEAD: usize = 0x600;
    pub const GET_UP: usize = 0x7c8;
    pub const IS_IN_COMBAT: usize = 0x7f0;
}
mod controller {
    pub const TARGET: usize = 0x6c;
    pub const CACHED_ACTOR: usize = 0x178;
    pub const IS_PAUSED: usize = 0x18b;
    pub const IS_INACTIVE: usize = 0x18c;
}
mod process {
    pub const PACKAGE: usize = 0x20;
    pub const PACKAGE_FLAGS: usize = 0x3c;
}

fn functions() -> Functions {
    vec![
        (0x1_404d_e3d0, is_ridden as *const c_void),
        (0x1_40db_4f20, no as *const c_void),
        (0x1_408a_22e0, nothing as *const c_void),
        (0x1_408a_2330, nothing as *const c_void),
        (0x1_4089_e7d0, update_target as *const c_void),
        (0x1_4089_e290, should_stop as *const c_void),
        (0x1_40df_f300, ignores_combat as *const c_void),
        (0x1_40d7_9b00, is_seated as *const c_void),
        (0x1_40e7_5ff0, no as *const c_void),
        (0x1_40db_8920, level as *const c_void),
        (0x1_4089_d3b0, update as *const c_void),
        (0x1_4089_d540, update_far as *const c_void),
        (0x1_40d5_9d60, end as *const c_void),
        (0x1_4089_e270, is_searching as *const c_void),
    ]
}

/// Somebody with a made-up table of functions.
fn somebody() -> Object {
    let table = zeroed(actor::SIZE);
    write(table, actor::IS_DEAD, is_dead as *const c_void);
    write(table, actor::GET_UP, get_up as *const c_void);
    write(table, actor::IS_IN_COMBAT, is_in_combat as *const c_void);
    let who = zeroed(actor::SIZE);
    write(who, 0, table);
    who
}

/// The notes that ours makes of the same frame.
fn ours(presence: Presence, is_over: bool, is_target_out_of_it: bool, is_paused: bool) -> Vec<Note> {
    if presence.is_suspended {
        return Vec::new();
    }
    if !presence.can_fight() {
        return vec![Note::Ended];
    }
    let mut notes = vec![Note::ChoseTarget, Note::AskedWhetherOver];
    match presence.course(is_over, is_target_out_of_it, is_paused) {
        Course::Ends => notes.push(Note::Ended),
        Course::Waits => {}
        Course::GoesOn { gets_up } => {
            notes.extend(gets_up.then_some(Note::GotUp));
            notes.push(Note::Updated { is_near: presence.is_near });
        }
    }
    notes
}

#[test]
#[ignore = "needs the game's executable"]
fn frames_have_the_same_parts() {
    /// The number of the player, and of whoever else somebody fights.
    const PLAYER: usize = 0x1_45aa_4390;
    const RESTRAINED: u32 = 6 << 17;
    const IS_SEARCHING: u32 = 0x4000;
    const HANDLES: [u32; 3] = [0, 0x77, 0x1234];

    let mut game = game();
    let player = game.global::<u32>(PLAYER);
    // SAFETY: nobody else uses the game now, and the number of the player is plain data.
    let number_before = unsafe { player.replace(HANDLES[1]) };
    let who = somebody();
    let fight = zeroed(0x200);
    let process = zeroed(0x400);
    let game = &raw mut *game;
    let mut random = Random::new(1);
    let mut all = Vec::new();
    with_stand_ins(game, &functions(), &mut || {
        for case in 0..cases(2_000) {
            let mut is_so = |odds: u32| random.below(odds) == 0;
            let presence = Presence {
                is_suspended: is_so(8),
                is_dead: is_so(8),
                is_processed: !is_so(8),
                is_only_ridden: is_so(8),
                is_restrained: is_so(6),
                is_seated: is_so(2),
                is_in_combat: !is_so(4),
                is_near: is_so(2),
            };
            let (is_over, ignores_combat, is_paused, is_searching) = (is_so(4), is_so(2), is_so(3), is_so(2));
            let target = random.below(3) as usize;
            write(who, actor::FLAGS, u32::from(presence.is_suspended) << 21);
            let life = if presence.is_restrained { RESTRAINED } else { random.below(6) << 17 };
            write(who, actor::LIFE, life);
            write(who, actor::PROCESS, if presence.is_processed { process } else { 0 });
            write(who, actor::CONTROLLER, fight);
            let marks = random.number();
            write(who, actor::MARKS, marks);
            write(who, actor::SHOWN_TARGET, 0x99_u32);
            write(fight, controller::TARGET, HANDLES[target]);
            write(fight, controller::IS_PAUSED, is_paused);
            stage(|stage| {
                *stage = Stage { presence: Some(presence), is_over, ignores_combat, is_searching, ..Stage::default() };
            });
            call!((*game), 0x1_40df_f330, fn(Object), who);

            let about = format!("case {case}: {presence:?}");
            let notes = stage(|stage| std::mem::take(&mut stage.notes));
            let is_target_out_of_it = target == 1 && ignores_combat;
            assert_eq!(ours(presence, is_over, is_target_out_of_it, is_paused), notes, "{about}");
            all.extend(notes);

            let seen = (read::<u32>(who, actor::SHOWN_TARGET), read::<u32>(who, actor::MARKS));
            if presence.is_suspended {
                assert_eq!(seen, (0x99, marks), "{about}");
            } else {
                let key =
                    |place: usize| (place != 0).then(|| ActorKey::from(KeyData::from_ffi(place as u64 | 1 << 32)));
                let (shown, searches) = presence.shown(key(target), is_searching);
                let handle = (0..3).find(|&place| key(place) == shown).map(|place| HANDLES[place]);
                let marks = marks & !IS_SEARCHING | if searches { IS_SEARCHING } else { 0 };
                assert_eq!(seen, (handle.unwrap(), marks), "{about}");
            }
        }
    });
    // SAFETY: as above.
    unsafe { player.write(number_before) };
    for note in [Note::GotUp, Note::Ended, Note::Updated { is_near: true }, Note::Updated { is_near: false }] {
        assert!(all.contains(&note), "nobody {note:?}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn packages_wake_people_up() {
    const CHOOSE_STYLE: usize = 0x1_4089_ea60;
    const SET_INACTIVE: usize = 0x1_408a_0000;
    const NO_COMBAT_ALERT: u32 = f4_ai::packages::rules::flags::Flags::NO_COMBAT_ALERT.bits();

    let mut game = game();
    let game = &raw mut *game;
    let (who, fight, process) = (somebody(), zeroed(0x200), zeroed(0x400));
    write(who, actor::PROCESS, process);
    write(fight, controller::CACHED_ACTOR, who);
    let functions: Functions =
        vec![(CHOOSE_STYLE, choose_style as *const c_void), (SET_INACTIVE, set_inactive as *const c_void)];
    for (is_inactive, has_package, flags) in [
        (true, true, NO_COMBAT_ALERT),
        (true, true, !NO_COMBAT_ALERT),
        (true, false, NO_COMBAT_ALERT),
        (false, true, 0),
    ] {
        write(fight, controller::IS_INACTIVE, is_inactive);
        write(process, process::PACKAGE, if has_package { process } else { 0 });
        write(process, process::PACKAGE_FLAGS, flags);
        stage(|stage| *stage = Stage::default());
        with_stand_ins(game, &functions, &mut || call!((*game), 0x1_4089_ec60, fn(Object, Object), fight, 0));
        let is_absorbed = has_package && flags & NO_COMBAT_ALERT != 0;
        let wakes = is_inactive && !is_absorbed;
        assert_eq!(read::<bool>(fight, controller::IS_INACTIVE), is_inactive && is_absorbed);
        let expected = [Some(Note::Styled), wakes.then_some(Note::Active(true))];
        assert_eq!(stage(|stage| stage.notes.clone()), expected.into_iter().flatten().collect::<Vec<_>>());
    }
}
