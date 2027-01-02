//! How the player's actions are carried out, what follows from them, and what others remember of them:
//! `f4_gameplay::player::controls::{acting, recent}` against the game.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_gameplay::player::controls::{
    Play,
    acting::{Aim, Consequence, Notice, Shooter, Stage, Weapon, act},
    recent::{PlayerAction, Recent, RecentSettings},
};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::{ActorKey, ReferenceKey};
use slotmap::{Key, KeyData};

/// Something that one side did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// An animation was asked for: by whom, which, and for what.
    Starts(u64, u32, u64),
    Begun(u32),
    Notice(Notice),
}

/// How things are. Answers about animations come from `random`, in the same order on both sides.
#[derive(Clone)]
struct Scene {
    random: Random,
    opponent: u64,
    picked: u64,
    /// Who still loads weapons, out of [`FOLLOWERS`].
    loading: [bool; 3],
    /// Who follows the controls and is not there any more.
    is_gone: [bool; 3],
    shooter: Option<Shooter>,
    steps: Vec<Step>,
}

const PLAYER: u64 = 1;
const FOLLOWERS: [u64; 3] = [PLAYER, 2, 3];

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static OBJECTS: Cell<[usize; 8]> = const { Cell::new([0; 8]) };
    static CONSEQUENCES: RefCell<Vec<Consequence>> = const { RefCell::new(Vec::new()) };
    static WEAPON: Cell<Weapon> = Cell::default();
    static IS_TOGETHER: Cell<bool> = const { Cell::new(false) };
}

fn with<R>(change: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| change(scene.as_mut().expect("there is a scene")))
}

fn actor(number: u64) -> ActorKey {
    KeyData::from_ffi(number | 1 << 32).into()
}

fn thing(number: u64) -> Option<ReferenceKey> {
    (number != 0).then(|| KeyData::from_ffi(number | 1 << 32).into())
}

fn number(key: impl Key) -> u64 {
    key.data().as_ffi() & 0xffff_ffff
}

fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

/// The game's object of somebody or something by its number, which begins with 1. 0 is nobody.
fn object(number: u64) -> usize {
    if number == 0 { 0 } else { OBJECTS.get()[number as usize] }
}

/// Like [`object`], for who lets go of it afterwards.
fn held(number: u64) -> usize {
    let object = object(number);
    if object != 0 {
        // SAFETY: one of our objects, which has its count there.
        unsafe { *((object + 0x28) as *mut u32) += 1 };
    }
    object
}

fn number_of(object: usize) -> u64 {
    if object == 0 {
        0
    } else {
        OBJECTS.get().iter().position(|&other| other == object).expect("a known object") as u64
    }
}

fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the game gives one of its objects, which has this field.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

impl Scene {
    fn starts(&mut self, actor: u64, play: u32, target: u64) -> bool {
        self.steps.push(Step::Starts(actor, play, target));
        // Nobody starts an animation for who is gone, and no random number is taken for them.
        !self.is_gone[actor as usize - 1] && chance(&mut self.random, 0.5)
    }
}

/// Our side, with the numbers that the game has for the actions.
struct Ours<'a> {
    scene: Scene,
    codes: &'a [[u8; 4]],
}

impl Ours<'_> {
    fn number(&self, play: Play) -> u32 {
        code_number(self.codes, play)
    }
}

impl Stage for Ours<'_> {
    fn target(&self, aim: Aim) -> Option<ReferenceKey> {
        thing(match aim {
            Aim::Opponent => self.scene.opponent,
            Aim::Picked => self.scene.picked,
        })
    }

    fn is_loading(&self, actor: ActorKey) -> bool {
        let index = number(actor) as usize - 1;
        self.scene.loading[index] && !self.scene.is_gone[index]
    }

    fn start(&mut self, actor: ActorKey, play: Play, target: Option<ReferenceKey>) -> bool {
        let play = self.number(play);
        self.scene.starts(number(actor), play, target.map_or(0, number))
    }

    fn begun(&mut self, play: Play) {
        self.scene.steps.push(Step::Begun(self.number(play)));
    }

    fn shooter(&self) -> Option<Shooter> {
        self.scene.shooter
    }

    fn notice(&mut self, notice: Notice) {
        self.scene.steps.push(Step::Notice(notice));
    }
}

/// What the game calls.
mod calls {
    use super::*;

    thread_local! {
        /// Objects that stand for actions, one for each number.
        pub static FORMS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
        /// The one that the game looks for next, as it asks for somebody by their place in the list.
        pub static ASKED: Cell<u64> = const { Cell::new(0) };
        pub static LAST_ASKED: Cell<u64> = const { Cell::new(0) };
    }

    pub extern "win64" fn default_objects() -> usize {
        FORMS.with_borrow(|forms| forms.as_ptr().addr())
    }

    pub extern "win64" fn resolve(handle: *const u32, place: *mut usize) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer.
        let handle = u64::from(unsafe { *handle });
        let is_gone = (1..=3).contains(&handle) && with(|scene| scene.is_gone[handle as usize - 1]);
        LAST_ASKED.set(handle);
        // SAFETY: as above.
        unsafe { place.write(if is_gone { 0 } else { held(handle) }) };
        !is_gone
    }

    pub extern "win64" fn is_loading(process: usize) -> bool {
        with(|scene| scene.loading[get::<u64>(process, 0x10) as usize - 1])
    }

    pub extern "win64" fn start(action: usize) -> bool {
        let form: usize = get(action, 0x18);
        let play = FORMS.with_borrow(|forms| forms.iter().position(|&other| other == form)).expect("a known form");
        // The list begins with four other fields.
        let play = play as u32 - 4;
        let who: usize = get(action, 8);
        let who = if who == 0 { LAST_ASKED.get() } else { number_of(who) };
        assert_eq!(get::<u32>(action, 0x20), 2);
        with(|scene| scene.starts(who, play, number_of(get(action, 0x10))))
    }

    pub extern "win64" fn begun(_: usize, play: u32) {
        with(|scene| scene.steps.push(Step::Begun(play)));
    }

    pub extern "win64" fn reloads() {
        with(|scene| scene.steps.push(Step::Notice(Notice::Reloads)));
    }

    pub extern "win64" fn clicks() {
        with(|scene| scene.steps.push(Step::Notice(Notice::Clicks)));
    }

    pub extern "win64" fn breathes() {
        with(|scene| scene.steps.push(Step::Notice(Notice::Breathes)));
    }

    pub extern "win64" fn opponent() -> usize {
        object(with(|scene| scene.opponent))
    }

    pub extern "win64" fn picked(_: usize, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(with(|scene| scene.picked) as u32) };
        handle
    }

    pub extern "win64" fn reach() -> f32 {
        100.0
    }

    pub extern "win64" fn controlling(_: usize, place: *mut usize) -> bool {
        let is_there = with(|scene| scene.shooter.is_some());
        // SAFETY: the game passes a place for a pointer.
        unsafe { place.write(if is_there { held(2) } else { 0 }) };
        is_there
    }

    pub extern "win64" fn weapon_index(_: usize, index: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a place for a number.
        unsafe { index.write(0) };
        index
    }

    /// The weapon of who shoots, or of the player.
    pub extern "win64" fn weapon(_: usize, place: *mut [usize; 2]) -> *mut [usize; 2] {
        let has_weapon = SCENE.with_borrow(|scene| {
            scene.as_ref().map_or(WEAPON.get().kind.is_some(), |scene| {
                scene.shooter.is_some_and(|shooter| shooter.has_simple_gun || shooter.rounds % 2 == 0)
            })
        });
        // SAFETY: the game passes a place for an object and its instance.
        unsafe { place.write([if has_weapon { object(7) } else { 0 }, 0]) };
        place
    }

    pub extern "win64" fn ammunition() -> usize {
        with(|scene| if scene.shooter.is_some_and(|shooter| shooter.has_ammunition) { object(7) } else { 0 })
    }

    pub extern "win64" fn rounds() -> u32 {
        with(|scene| scene.shooter.map_or(0, |shooter| shooter.rounds))
    }

    pub extern "win64" fn points() -> f32 {
        with(|scene| scene.shooter.map_or(0.0, |shooter| shooter.points))
    }

    pub extern "win64" fn values() -> usize {
        object(7)
    }

    // What follows from an action.

    fn follows(consequence: Consequence) {
        CONSEQUENCES.with_borrow_mut(|consequences| consequences.push(consequence));
    }

    pub extern "win64" fn attack_state() -> u32 {
        WEAPON.get().attack_state
    }

    pub extern "win64" fn is_in_combat() -> bool {
        WEAPON.get().is_in_combat
    }

    pub extern "win64" fn is_power_attacking() -> bool {
        IS_TOGETHER.get()
    }

    /// The arguments say which shout: the last one is the kind of line.
    pub extern "win64" fn shouts(_: usize, _: usize, _: usize, group: u32, line: u32) {
        assert_eq!(group, 3);
        follows(match line {
            25 | 26 => Consequence::ShoutsAtBlow { is_power_attack: line == 26 },
            27 => Consequence::ShoutsAtBash,
            other => panic!("{other}"),
        });
    }

    pub extern "win64" fn vats(_: usize, is_together: bool, target: usize) {
        follows(Consequence::TellVats { is_together, target: thing(number_of(target)) });
    }

    pub extern "win64" fn note(_: usize, action: u32, thing: usize) {
        assert_eq!(thing, 0);
        follows(Consequence::Note(PlayerAction::ALL[action as usize - 1]));
    }

    pub extern "win64" fn tell(_: usize, event: *const usize) {
        // SAFETY: the event is the weapon.
        assert_eq!(unsafe { *event }, object(7));
        follows(Consequence::TellOfAttack);
    }

    pub extern "win64" fn prepare() {
        follows(Consequence::PrepareSounds);
    }

    pub extern "win64" fn length() -> u32 {
        u32::from(IS_TOGETHER.get())
    }
}

/// Runs `action` while the game calls these functions instead of its own. The tests here need different ones.
///
/// Their signatures have to be those of the original, or leave out arguments that are not needed.
fn with_replaced(game: &mut Game, replaced: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    /// The start of each function, which is put back also if `action` panics.
    struct Starts(Vec<(usize, [u8; 16])>);
    impl Drop for Starts {
        fn drop(&mut self) {
            for &(address, start) in &self.0 {
                // SAFETY: the image is writable, and this is what was there.
                unsafe { (address as *mut [u8; 16]).write_unaligned(start) };
            }
        }
    }

    // SAFETY: all of these are addresses of functions.
    let start = |&(address, _): &(usize, _)| (address, unsafe { (address as *const [u8; 16]).read_unaligned() });
    let _starts = Starts(replaced.iter().map(start).collect());
    for &(address, function) in replaced {
        // SAFETY: see above.
        unsafe { game.replace(address, function) };
    }
    action(game);
}

/// Reads which action has which number: the game's list of names and letters for default objects.
fn codes(game: &Game) -> Vec<[u8; 4]> {
    const LIST: usize = 0x1_436e_bc50;
    const COUNT: usize = 0x18a;
    const ENTRY: usize = 0x20;
    // SAFETY: a list in the game's data.
    (0..COUNT).map(|index| unsafe { game.global::<[u8; 4]>(LIST + index * ENTRY + 12).read() }).collect()
}

fn code_number(codes: &[[u8; 4]], play: Play) -> u32 {
    codes.iter().position(|code| *code == play.code()).expect("the game has all of them") as u32
}

/// Makes the objects, of which 1 to 3 follow the controls, 4 to 6 are things, and 7 is a weapon.
fn make_objects(game: &Game) {
    let mut functions = [nothing as *const c_void; 0x140];
    functions[0x7f0 / 8] = calls::is_in_combat as *const c_void;
    let functions = Box::leak(Box::new(functions)).as_ptr().addr();
    let mut values = [nothing as *const c_void; 4];
    values[1] = calls::points as *const c_void;
    let values = Box::leak(Box::new(values)).as_ptr().addr();
    let made = std::array::from_fn(|index| {
        let object = Box::leak(Memory::new());
        object.set(0, functions);
        // Nobody lets go of it for the last time.
        object.set(0x28, 0x10_0200u32);
        object.set(0x58, values);
        let process = Box::leak(Memory::new());
        process.set(0x10, index as u64);
        object.set(0x300, process.address());
        object.address()
    });
    OBJECTS.set(made);
    let singletons =
        [(0x1_45aa_4388, made[1]), (0x1_458e_2b30, made[6]), (0x1_458e_2a30, made[6]), (0x1_45a5_c978, made[6])];
    for (place, address) in singletons {
        // SAFETY: the game keeps the address of each there.
        unsafe { *game.global::<usize>(place) = address };
    }
    // SAFETY: the handle of the player.
    unsafe { *game.global::<u32>(0x1_45aa_4390) = PLAYER as u32 };
}

#[test]
#[ignore = "needs the game's executable"]
fn actions_are_carried_out_alike() {
    use calls::*;

    let mut game = game();
    let replaced: [(usize, *const c_void); 19] = [
        (0x1_4006_b2a0, default_objects as *const c_void),
        (0x1_4002_3740, resolve as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_40e3_8f20, is_loading as *const c_void),
        (0x1_40f1_e880, start as *const c_void),
        (0x1_40eb_1560, begun as *const c_void),
        (0x1_40ae_20c0, reloads as *const c_void),
        (0x1_4082_f530, clicks as *const c_void),
        (0x1_40d9_4090, breathes as *const c_void),
        (0x1_410a_e1c0, opponent as *const c_void),
        (0x1_409d_ddf0, picked as *const c_void),
        (0x1_40df_cc00, reach as *const c_void),
        (0x1_40e0_f810, controlling as *const c_void),
        (0x1_40df_fdd0, weapon_index as *const c_void),
        (0x1_40df_fd00, weapon as *const c_void),
        (0x1_40db_4ea0, ammunition as *const c_void),
        (0x1_40d8_ea40, rounds as *const c_void),
        (0x1_4006_b1f0, values as *const c_void),
        (0x1_4002_44d0, nothing as *const c_void),
    ];
    let carry_out = |game: &Game| {
        make_objects(game);
        let codes = codes(game);
        let forms: Vec<_> = (0..codes.len() + 4).map(|_| Box::leak(Box::new(0u128)) as *const u128 as usize).collect();
        FORMS.set(forms);
        let mut controls = Memory::new();
        let followers = FOLLOWERS.map(|number| number as u32);
        controls.set(0x1c0, followers.as_ptr());
        controls.set(0x1d0, 3u32);
        let weapon = object(7);

        let random = &mut Random::new(7);
        for round in 0..60_000 {
            let scene = Scene {
                random: Random::new(round),
                opponent: [0, 4][random.below(2) as usize],
                picked: [0, 5][random.below(2) as usize],
                loading: [(); 3].map(|()| chance(random, 0.3)),
                is_gone: [false, chance(random, 0.1), chance(random, 0.1)],
                shooter: chance(random, 0.9).then(|| Shooter {
                    has_simple_gun: chance(random, 0.6),
                    has_ammunition: chance(random, 0.6),
                    rounds: random.below(3),
                    points: if chance(random, 0.5) { 0.0 } else { 20.0 },
                }),
                steps: Vec::new(),
            };
            // Something else than a gun, or a gun that charges while it reloads.
            let is_gun = scene.shooter.is_some_and(|shooter| shooter.has_simple_gun || shooter.rounds == 2);
            let charges = scene.shooter.is_some_and(|shooter| !shooter.has_simple_gun);
            // SAFETY: the weapon is one of our objects, which is large enough.
            unsafe {
                *((weapon + 0x2cf) as *mut u8) = if is_gun { 9 } else { 3 };
                *((weapon + 0x2a8) as *mut u32) = u32::from(charges) << 3;
            }
            let count = 1 + random.below(3);
            controls.set(0x1d0, count);
            let play = Play::ALL[random.below(Play::ALL.len() as u32) as usize];

            SCENE.set(Some(scene.clone()));
            // SAFETY: the function gets its object, an action, and how important it is.
            let theirs = unsafe {
                game.function::<extern "win64" fn(usize, u32, u32) -> bool>(0x1_40f4_2fe0)(
                    controls.address(),
                    code_number(&codes, play),
                    2,
                )
            };
            let their_steps = SCENE.take().expect("just set").steps;
            let mut ours = Ours { scene, codes: &codes };
            let followers = FOLLOWERS.map(actor);
            let has_acted = act(play, actor(PLAYER), &followers[..count as usize], &mut ours);
            assert_eq!(ours.scene.steps, their_steps, "{play:?}, round {round}, {:?}", ours.scene.shooter);
            assert_eq!(has_acted, theirs, "{play:?}, round {round}");
        }
    };
    with_replaced(&mut game, &replaced, carry_out);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_follows_from_attacks() {
    use calls::*;

    let mut game = game();
    let replaced: [(usize, *const c_void); 10] = [
        (0x1_40df_fd00, weapon as *const c_void),
        (0x1_40e0_07c0, attack_state as *const c_void),
        (0x1_4102_2e80, shouts as *const c_void),
        (0x1_40fe_10d0, vats as *const c_void),
        (0x1_40eb_3400, note as *const c_void),
        (0x1_40ec_3a00, nothing as *const c_void),
        (0x1_40ee_bbf0, tell as *const c_void),
        (0x1_40e7_9240, prepare as *const c_void),
        (0x1_41b4_2170, length as *const c_void),
        (0x1_40e0_0bc0, is_power_attacking as *const c_void),
    ];
    let attack = |game: &Game| {
        make_objects(game);
        let codes = codes(game);
        SCENE.set(None);
        let weapon = object(7);
        let random = &mut Random::new(11);
        for _ in 0..50_000 {
            let attack = Weapon {
                kind: chance(random, 0.9).then(|| random.below(12) as i8 - 1),
                attack_state: random.below(9),
                is_in_combat: chance(random, 0.5),
            };
            WEAPON.set(attack);
            IS_TOGETHER.set(chance(random, 0.5));
            // SAFETY: the weapon is one of our objects.
            unsafe { *((weapon + 0x2cf) as *mut i8) = attack.kind.unwrap_or(0) };
            let target = [0, 4][random.below(2) as usize];
            if chance(random, 0.2) {
                // SAFETY: the function gets the player and the index of an item.
                unsafe { game.function::<extern "win64" fn(usize, u32)>(0x1_40eb_5b10)(object(PLAYER), 0) };
                assert_eq!(attack.swings(IS_TOGETHER.get()), CONSEQUENCES.take(), "{attack:?}");
                continue;
            }
            let play = Play::ALL[random.below(Play::ALL.len() as u32) as usize];
            let mut data = Memory::new();
            data.set(0x10, object(target));
            // SAFETY: the function gets the player, an action and what it was started with.
            unsafe {
                game.function::<extern "win64" fn(usize, u32, usize)>(0x1_40eb_1560)(
                    object(PLAYER),
                    code_number(&codes, play),
                    data.address(),
                );
            }
            let ours = attack.begins(play, thing(target), IS_TOGETHER.get());
            assert_eq!(ours, CONSEQUENCES.take(), "{play:?}, {attack:?}");
        }
    };
    let swing: [(usize, *const c_void); 1] = [(0x1_40e0_03b0, nothing as *const c_void)];
    with_replaced(&mut game, &[&replaced[..], &swing].concat(), attack);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_actions_are_recent() {
    extern "win64" fn handle_of(place: *mut u32, thing: usize) -> *mut u32 {
        // SAFETY: the game passes a place for a handle.
        unsafe { place.write(number_of(thing) as u32) };
        place
    }
    extern "win64" fn resolve(handle: *const u32, place: *mut usize) -> bool {
        // SAFETY: the game passes a handle and a place for a pointer.
        unsafe { place.write(held(u64::from(*handle))) };
        true
    }

    /// The player talks to nobody.
    extern "win64" fn talks_to(_: usize, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(0) };
        handle
    }

    /// Where the player has the last action.
    const LAST: usize = 0xb18;

    let mut game = game();
    let replaced: [(usize, *const c_void); 5] = [
        (0x1_4000_a8a0, handle_of as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_40e2_a230, talks_to as *const c_void),
        (0x1_4000_ab60, resolve as *const c_void),
        (0x1_403f_4c10, nothing as *const c_void),
    ];
    let remember = |game: &Game| {
        make_objects(game);
        WEAPON.set(Weapon::default());
        let lists = Box::leak(Memory::new());
        let player = object(PLAYER);
        // SAFETY: the game keeps its list of people there, and the handle of nobody.
        unsafe {
            *game.global::<usize>(0x1_458c_ee98) = lists.address();
            *game.global::<u32>(0x1_438c_ce04) = 0;
        }
        for seed in 0..300 {
            let random = &mut Random::new(seed);
            let settings: RecentSettings = game.settings(seed);
            let mut recent = Recent::default();
            // SAFETY: the player has 15 actions, all unused here, and no last one.
            unsafe {
                *((player + LAST) as *mut u32) = 15;
                for action in 0..15 {
                    // The time, the thing, and the next action.
                    *((player + 0xa64 + action * 12) as *mut [u32; 3]) = [0, 0, 16];
                }
            }
            for _ in 0..200 {
                let action = PlayerAction::ALL[random.below(PlayerAction::ALL.len() as u32) as usize];
                let about = [0, 4, 5, 6][random.below(4) as usize];
                // SAFETY: the functions get the player, and an action and a thing where they are about one.
                unsafe {
                    match random.below(6) {
                        0..=2 => {
                            game.function::<extern "win64" fn(usize, u32, usize)>(0x1_40eb_3400)(
                                player,
                                action as u32,
                                object(about),
                            );
                            recent.add(action, thing(about), &settings);
                        }
                        3 => {
                            game.function::<extern "win64" fn(usize, u32, usize)>(0x1_40eb_3540)(
                                player,
                                action as u32,
                                object(about),
                            );
                            recent.remove(action, thing(about));
                        }
                        4 if chance(random, 0.3) => {
                            game.function::<extern "win64" fn(usize, usize)>(0x1_40eb_3680)(player, object(about));
                            recent.forget(thing(about));
                        }
                        _ => {
                            let seconds = random.between(0.0, 0.7);
                            *game.global::<f32>(0x1_45b5_b6d0) = seconds;
                            game.function::<extern "win64" fn(usize)>(0x1_40ec_0c60)(player);
                            recent.update(seconds);
                        }
                    }
                }
                // SAFETY: both functions get the player, and one a place for a handle.
                let (last, about) = unsafe {
                    let mut handle = 0;
                    let last = game.function::<extern "win64" fn(usize) -> u32>(0x1_40eb_3370)(player);
                    game.function::<extern "win64" fn(usize, *mut u32)>(0x1_40eb_3390)(player, &mut handle);
                    (last, u64::from(handle))
                };
                let ours = recent.last().map_or((0, 0), |(action, about)| (action as u32, about.map_or(0, number)));
                assert_eq!(ours, (last, about), "seed {seed}");
                for &action in PlayerAction::ALL {
                    // SAFETY: the function gets the player and an action.
                    let theirs = unsafe {
                        game.function::<extern "win64" fn(usize, u32) -> bool>(0x1_40eb_3340)(player, action as u32)
                    };
                    assert_eq!(recent.contains(action), theirs, "seed {seed}, {action:?}");
                }
            }
        }
    };
    with_replaced(&mut game, &replaced, remember);
}
