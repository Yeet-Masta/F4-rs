//! How far attacks have come, what can begin, and how a gun is held.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::combat::{
    actor::hands::{Ending, Freedom, GunMove, GunPose, Gunman, Hands, Held, Interruption, Use},
    aim::motion::Act,
    attacks::{AttackState, EquipIndex, GunState},
};
use f4_core::random::Random;
use f4_oracle::game::Game;

use super::{
    crowd::{Crowd, place, process},
    enmity::cases,
    entries::{Functions, with_stand_ins},
    town::{Object, call, read, write, zeroed},
};

/// What the game did.
#[derive(Clone, Debug, PartialEq)]
enum Note {
    /// An action, by its place among the default objects, and what came with it.
    Acted(usize, u32),
    SoundEnded,
    ArrowDropped(u32),
    KeptDown(bool),
}

/// What the stand-ins answer.
#[derive(Default)]
struct Stage {
    freedom: Freedom,
    pose: GunPose,
    can_move: bool,
    is_casting: bool,
    is_held: bool,
    asked: (usize, u32),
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

/// Actions are where the game has them among its default objects.
extern "win64" fn default_objects() -> *const usize {
    static ACTIONS: [usize; 0x200] = {
        let mut actions = [0; 0x200];
        let mut index = 0;
        while index < actions.len() {
            actions[index] = index * 8;
            index += 1;
        }
        actions
    };
    ACTIONS.as_ptr()
}

extern "win64" fn begin_action(to: Object, _: u32, _: Object, action: usize, _: Object, data: u32) -> Object {
    stage(|stage| stage.asked = (action, data));
    to
}

extern "win64" fn end_action(_: Object) {}

extern "win64" fn do_action(_: Object) -> bool {
    let (action, data) = stage(|stage| stage.asked);
    note(Note::Acted(action, data));
    stage(|stage| stage.can_move)
}

extern "win64" fn perform(_: Object, action: usize, _: Object) -> bool {
    note(Note::Acted(action, 0));
    stage(|stage| stage.can_move)
}

extern "win64" fn end_sound(_: Object) {
    note(Note::SoundEnded);
}

extern "win64" fn keep_down(_: Object, _: Object, is_down: bool) {
    note(Note::KeptDown(is_down));
}

extern "win64" fn is_casting(_: Object, _: u32) -> bool {
    stage(|stage| stage.is_casting)
}

extern "win64" fn graph_bool(_: Object, variable: u32, to: &mut bool) -> bool {
    /// What the movements say: that an attack can begin, that it cannot, and that something holds them.
    const IS_READY: u32 = 0x1a;
    const IS_NOT_READY: u32 = 0x1b;
    const IS_HELD: u32 = 0x15;
    *to = match variable {
        IS_READY => true,
        IS_NOT_READY => stage(|stage| !stage.freedom.is_ready),
        IS_HELD => stage(|stage| stage.is_held),
        _ => unreachable!("a variable that nobody knows: {variable:#x}"),
    };
    true
}

extern "win64" fn graph_integer(_: Object, variable: u32, to: &mut i32) -> bool {
    /// Whether the muzzle is down, and how the gun is held otherwise.
    const IS_DOWN: u32 = 0x18;
    const CARE: u32 = 0x19;
    *to = match variable {
        IS_DOWN => stage(|stage| stage.pose.is_down.into()),
        CARE => stage(|stage| stage.pose.care),
        _ => unreachable!("a variable that nobody knows: {variable:#x}"),
    };
    true
}

extern "win64" fn model(_: Object, _: bool) -> Object {
    0
}

extern "win64" fn drop_arrow(_: Object, _: Object, index: u32) {
    note(Note::ArrowDropped(index));
}

/// All functions that stand in for others.
fn functions(crowd: &Crowd) -> Functions {
    /// Where an actor has the movements, and where their table has these.
    const GRAPH: usize = 0x48;
    const BOOL: usize = 0x88;
    const INTEGER: usize = 0x90;
    const MODEL: usize = 0x508;
    const DROP_ARROW: usize = 0x770;
    let mut all: Functions = vec![
        (0x1_4006_b2a0, default_objects as *const c_void),
        (0x1_4016_a990, begin_action as *const c_void),
        (0x1_4016_a880, end_action as *const c_void),
        (0x1_40f1_e880, do_action as *const c_void),
        (0x1_40e0_4fb0, perform as *const c_void),
        (0x1_40e6_f5d0, end_sound as *const c_void),
        (0x1_4081_d3d0, keep_down as *const c_void),
        (0x1_40e1_3750, is_casting as *const c_void),
    ];
    for who in [0, 1] {
        let (table, graph): (Object, Object) = (read(crowd.address(who), 0), read(crowd.address(who), GRAPH));
        let own = [
            (graph, BOOL, graph_bool as *const c_void),
            (graph, INTEGER, graph_integer as *const c_void),
            (table, MODEL, model as *const c_void),
            (table, DROP_ARROW, drop_arrow as *const c_void),
        ];
        for (table, place, function) in own {
            let address = read(table, place);
            if all.iter().all(|&(other, _)| other != address) {
                all.push((address, function));
            }
        }
    }
    all
}

/// Where somebody has their fists.
const BARE: EquipIndex = EquipIndex(0);
/// Every state that an attack can have.
const STATES: [AttackState; 17] = [
    AttackState::None,
    AttackState::Draw,
    AttackState::Swing,
    AttackState::Hit,
    AttackState::NextAttack,
    AttackState::FollowThrough,
    AttackState::Bash,
    AttackState::BowDraw,
    AttackState::BowAttached,
    AttackState::BowDrawn,
    AttackState::BowReleasing,
    AttackState::BowReleased,
    AttackState::BowNextAttack,
    AttackState::BowFollowThrough,
    AttackState::Fire,
    AttackState::Firing,
    AttackState::Fired,
];
const GUN_STATES: [GunState; 9] = [
    GunState::None,
    GunState::Relaxed,
    GunState::Down,
    GunState::Alert,
    GunState::Reloading,
    GunState::Ready,
    GunState::Sighted,
    GunState::Firing,
    GunState::FiringSighted,
];

fn any<T: Copy>(all: &[T], random: &mut Random) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// The place of an action among the default objects, as the stand-ins give it.
fn action(act: Act) -> usize {
    let place = match act {
        Act::LowerBow => 0x28,
        Act::StopFiring => 0x27,
        _ => unreachable!("an act that ends nothing"),
    };
    0x20 + 8 * place
}

/// Hands with up to three weapons, here and in the game.
fn make_hands(who: Object, random: &mut Random) -> (Hands, Vec<Object>) {
    /// What the game has of something that somebody holds.
    const SIZE: usize = 0x28;
    const INDEX: usize = 0x18;
    const DATA: usize = 0x20;
    let count = random.below(4) as usize;
    let items = zeroed(SIZE * 4);
    let mut hands = Hands::default();
    let mut data = Vec::new();
    // There can also be something else than a weapon.
    let other = random.below(5) as usize;
    for place in 0..count {
        let item = items + place * SIZE;
        /// The type of form, what one does with a weapon, and its flags.
        const TYPE: usize = 0x1a;
        const KIND: usize = 0x2cf;
        const FLAGS: usize = 0x2a8;
        let kind = random.below(12) as u8;
        let is_automatic = random.below(3) == 0;
        let form = zeroed(0x400);
        write(form, TYPE, if place == other { 0x1d_u8 } else { 0x2b });
        write(form, KIND, kind);
        write(form, FLAGS, u32::from(is_automatic) << 15);
        let own = zeroed(0x60);
        write(own, 8, 0x1000_u32);
        write(item, 0, form);
        write(item, INDEX, place as u32);
        write(item, DATA, own);
        if place != other {
            let use_of = match kind {
                0..=6 => Use::Strike,
                7..=9 => Use::Shoot,
                _ => Use::Throw,
            };
            hands.take(Held { index: EquipIndex(place as u32), use_of, is_automatic, state: AttackState::None });
            data.push(own);
        }
    }
    /// Where the part of a process for those who are near has the list of what they hold.
    const LIST: usize = 0x288;
    let middle: Object = read(read(who, place::PROCESS), process::MIDDLE);
    write(middle, LIST, items);
    write(middle, LIST + 0x10, count as u32);
    (hands, data)
}

/// Asks the game how far an attack is, and everything that follows from it.
fn answers_of_game(game: &Game, who: Object, index: u32) -> Vec<u32> {
    let ask = |address: usize| {
        // SAFETY: each of these functions takes an actor and where something is held.
        let function = unsafe { game.function::<unsafe extern "win64" fn(Object, u32) -> bool>(address) };
        // SAFETY: the actor is the game's own.
        u32::from(unsafe { function(who, index) })
    };
    let mut answers = vec![call!(game, 0x1_40e0_07c0, fn(Object, u32) -> u32, who, index)];
    // Attacks, begins, is under way, is ranged, shoots, can shoot, can throw.
    const QUESTIONS: [usize; 7] =
        [0x1_40e0_0a20, 0x1_40e0_0b50, 0x1_40e0_0ae0, 0x1_40e0_0c70, 0x1_40e0_0cb0, 0x1_40e0_0f60, 0x1_40e0_0fb0];
    answers.extend(QUESTIONS.map(ask));
    answers
}

fn answers_of_ours(hands: &Hands, index: u32, freedom: Freedom) -> Vec<u32> {
    let (place, index) = (EquipIndex(index), (index != u32::MAX).then_some(EquipIndex(index)));
    // The original can also be asked about any place at all here, which nobody does.
    let can_throw_at_all =
        freedom.is_ready && !freedom.is_forbidden && freedom.gun != GunState::Reloading && !hands.is_starting(None);
    let can_throw = index.map_or(can_throw_at_all, |index| hands.can_throw(index, freedom));
    let all = [
        hands.is_attacking(index),
        hands.is_starting(index),
        hands.is_under_way(index),
        hands.is_ranged(index),
        hands.is_shooting(index),
        hands.can_shoot(place, freedom),
        can_throw,
    ];
    let state = hands.state(place) as u32;
    [state].into_iter().chain(all.map(u32::from)).collect()
}

/// Runs something with the game while all stand-ins are there.
fn with_game<R>(crowd: &mut Crowd, action: &mut dyn FnMut(&Game) -> R) -> R {
    let functions = functions(crowd);
    let pointer: *mut Game = &mut *crowd.town.game;
    // SAFETY: nobody else uses the game now.
    with_stand_ins(pointer, &functions, &mut || action(unsafe { &*pointer }))
}

#[test]
#[ignore = "needs the game's files"]
fn attacks_go_the_same_way() {
    let random = &mut Random::new(1);
    let mut crowd = Crowd::new(random);
    let who = crowd.address(1);
    with_game(&mut crowd, &mut |game| {
        for case in 0..cases(20_000) {
            let (mut hands, data) = make_hands(who, random);
            let helpless = (random.below(4) == 0, random.below(2) == 0);
            let freedom = Freedom {
                is_forbidden: random.below(6) == 0,
                is_ready: random.below(6) != 0,
                is_helpless: helpless.0 && !helpless.1,
                is_staggered: random.below(5) == 0,
                gun: any(&GUN_STATES, random),
            };
            stage(|stage| {
                *stage = Stage { freedom, can_move: true, ..Stage::default() };
                (stage.is_casting, stage.is_held) = (random.below(6) == 0, random.below(6) == 0);
            });
            fill(who, freedom, helpless);
            for _ in 0..8 {
                let index = random.below(5);
                let mut ours = Vec::new();
                match random.below(10) {
                    0 => {
                        hands.clear();
                        call!(game, 0x1_40d7_e080, fn(Object), who);
                        // That also lets go of the gun.
                        write_gun(who, freedom.gun);
                    }
                    1 => {
                        for Interruption { index, ending, has_sound, has_arrow } in hands.interrupt(BARE) {
                            ours.push(match ending {
                                Ending::Act(act, index) => Note::Acted(action(act), index.0),
                                Ending::Release => Note::Acted(0x20 + 8 * 0x27, 0),
                                Ending::Halt => Note::Acted(0x20 + 8 * 0x35, 0),
                            });
                            ours.extend(has_sound.then_some(Note::SoundEnded));
                            ours.extend(has_arrow.then_some(Note::ArrowDropped(index.0)));
                        }
                        call!(game, 0x1_40df_d2e0, fn(Object), who);
                    }
                    2 | 3 => {
                        let index = (random.below(2) == 0).then_some(EquipIndex(index));
                        for ending in hands.stop(index, BARE) {
                            let Ending::Act(act, index) = ending else { unreachable!("a blow cannot be stopped") };
                            ours.push(Note::Acted(action(act), index.0));
                        }
                        let index = index.map_or(u32::MAX, |EquipIndex(index)| index);
                        call!(game, 0x1_40e0_1170, fn(Object, u32), who, index);
                    }
                    _ => {
                        let state = any(&STATES, random);
                        if hands.set_state(EquipIndex(index), state) {
                            ours.push(Note::SoundEnded);
                        }
                        call!(game, 0x1_40e0_0870, fn(Object, u32, u32), who, index, state as u32);
                    }
                }
                let theirs = stage(|stage| std::mem::take(&mut stage.notes));
                assert_eq!(ours, theirs, "case {case}: {hands:?}");
                let states: Vec<u32> = data.iter().map(|&data| read(data, 0x38)).collect();
                let own: Vec<_> = hands.weapons().iter().map(|held| held.state as u32).collect();
                assert_eq!(own, states, "case {case}: {hands:?}");
                assert_eq!(hands.strike() as u32, read::<u32>(who, place::POSTURE) >> 25 & 7, "case {case}: {hands:?}");
                for index in [0, 1, 2, 3, u32::MAX] {
                    let (ours, theirs) = (answers_of_ours(&hands, index, freedom), answers_of_game(game, who, index));
                    assert_eq!(ours, theirs, "case {case}: {index} of {hands:?} with {freedom:?}");
                }
                check_whole_body(game, who, &hands, freedom);
            }
        }
    });
}

/// Compares what is asked about somebody and not about one weapon.
fn check_whole_body(game: &Game, who: Object, hands: &Hands, freedom: Freedom) {
    let ask = |address: usize| {
        // SAFETY: each of these functions takes an actor.
        let function = unsafe { game.function::<unsafe extern "win64" fn(Object) -> bool>(address) };
        // SAFETY: the actor is the game's own.
        unsafe { function(who) }
    };
    let is_busy =
        freedom.gun == GunState::Reloading || freedom.is_staggered || stage(|stage| stage.is_casting || stage.is_held);
    let ours = [
        hands.can_strike(freedom),
        hands.can_bash(freedom),
        hands.can_parry(freedom),
        hands.is_starting(None) || is_busy,
        hands.is_attacking(None) || is_busy,
        hands.strike() != AttackState::None,
        matches!(hands.strike(), AttackState::Draw | AttackState::Swing),
        matches!(hands.strike(), AttackState::Draw | AttackState::Swing | AttackState::Hit),
        hands.strike() == AttackState::Bash,
    ];
    const QUESTIONS: [usize; 9] = [
        0x1_40e0_0ee0,
        0x1_40e0_1000,
        0x1_40e0_1060,
        0x1_40e0_0d90,
        0x1_40e0_0e60,
        0x1_40e0_0c10,
        0x1_40e0_0c30,
        0x1_40e0_0c50,
        0x1_40e0_0d10,
    ];
    assert_eq!(ours, QUESTIONS.map(ask), "{hands:?} with {freedom:?}");
    let places = [
        (hands.shooter(), 0x1_40df_ff60_usize, 0),
        (hands.index_of(AttackState::Firing), 0x1_40e0_0090, AttackState::Firing as u32),
        (hands.index_of(AttackState::Swing), 0x1_40e0_0090, AttackState::Swing as u32),
    ];
    for (ours, address, state) in places {
        let mut index = 0_u32;
        // SAFETY: the signature of both, of which the first one ignores the last argument.
        unsafe {
            game.function::<unsafe extern "win64" fn(Object, &mut u32, u32) -> Object>(address)(who, &mut index, state)
        };
        assert_eq!(ours.map_or(u32::MAX, |EquipIndex(index)| index), index, "{hands:?}");
    }
}

fn write_gun(who: Object, gun: GunState) {
    const POSTURE: usize = 0x134;
    write(who, POSTURE, read::<u32>(who, POSTURE) & !(0xf << 14) | (gun as u32) << 14);
}

/// Writes how free somebody is into the game. They can be knocked down, and have a race that attacks all the same.
fn fill(who: Object, freedom: Freedom, (is_down, attacks_all_the_same): (bool, bool)) {
    const POSTURE: usize = 0x134;
    const KNOCKED_DOWN: u32 = 7 << 21;
    let posture = read::<u32>(who, place::POSTURE) & !(0xf << 21 | 7 << 25);
    write(who, place::POSTURE, if is_down { posture | KNOCKED_DOWN } else { posture });
    let more = read::<u32>(who, POSTURE) & !(1 << 9);
    write(who, POSTURE, more | u32::from(freedom.is_staggered) << 9);
    write_gun(who, freedom.gun);
    let others = read::<u32>(who, place::OTHER_FLAGS) & !(1 << 20);
    write(who, place::OTHER_FLAGS, others | u32::from(freedom.is_forbidden) << 20);
    const RACE: usize = 0x418;
    const RACE_FLAGS: usize = 0x1d8;
    let race = zeroed(0x700);
    write(race, RACE_FLAGS, u32::from(attacks_all_the_same) << 7);
    write(who, RACE, race);
}

/// Our side of somebody who holds a gun in another way.
struct Ours {
    notes: Vec<Note>,
    can_move: bool,
}

impl Gunman for Ours {
    fn stop_attacks(&mut self) {
        // The hands are empty here but for a blow, which cannot be stopped.
    }
    fn move_gun(&mut self, movement: GunMove) -> bool {
        let place = match movement {
            GunMove::Sight => 0x6e,
            GunMove::LeaveSight => 0x6f,
            GunMove::LowerMuzzle => 0x90,
            GunMove::Relax => 0x91,
            GunMove::Alert => 0x92,
            GunMove::Ready => 0x93,
        };
        self.notes.push(Note::Acted(0x20 + 8 * place, 0));
        self.can_move
    }
    fn keep_down(&mut self, is_down: bool) {
        self.notes.push(Note::KeptDown(is_down));
    }
}

#[test]
#[ignore = "needs the game's files"]
fn guns_are_held_the_same() {
    let random = &mut Random::new(2);
    let mut crowd = Crowd::new(random);
    let addresses = [0, 1].map(|who| crowd.address(who));
    with_game(&mut crowd, &mut |game| {
        for state in GUN_STATES {
            for wanted in GUN_STATES {
                for other in 0..32 {
                    let bit = |place: u32| other >> place & 1 == 1;
                    let pose = GunPose { state, is_down: bit(0), care: other >> 3 };
                    let (is_player, can_move) = (bit(1), bit(2));
                    let who = addresses[usize::from(!is_player)];
                    write_gun(who, state);
                    stage(|stage| *stage = Stage { pose, can_move, ..Stage::default() });
                    let mut ours = Ours { notes: Vec::new(), can_move };
                    let can = pose.change(wanted, is_player, &mut ours);
                    let theirs = call!(game, 0x1_40e0_5100, fn(Object, u32) -> bool, who, wanted as u32);
                    let notes = stage(|stage| std::mem::take(&mut stage.notes));
                    assert_eq!((can, ours.notes), (theirs, notes), "{pose:?} to {wanted:?}, {is_player}");
                }
            }
        }
    });
}
