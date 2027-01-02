//! What happens when the player uses what they look at, and the choices that perks add to that:
//! `f4_gameplay::player::{controls::using, looks_at::Choices}` against the game.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_gameplay::player::{
    controls::using::{Refusal, UseDeed, UseSettings, Used, User, Uses, Way},
    looks_at::{Choice, Choices, last_line},
};
use f4_oracle::{
    game::{Game, game, text},
    shading::{Memory, nothing},
};
use f4_world::ReferenceKey;
use slotmap::{Key, KeyData};

const UI: usize = 0x1_458d_0898;
const PLAYER: usize = 0x1_45aa_4388;
const CONTROLS: usize = 0x1_459d_a218;
const CLOCK: usize = 0x1_45ac_7a08;
/// What the camera can show.
const SHOWN: usize = 0x1_45ac_7ba0;
/// How many things there are. The player is 0.
const THINGS: usize = 7;
/// The thing whose number the mark for a companion has.
const PLACE: u64 = 6;

/// How things are. Whether deeds work comes from `random`, in the same order on both sides.
#[derive(Clone)]
struct Scene {
    random: Random,
    user: User,
    things: [Used; THINGS],
    has_place: bool,
    deeds: Vec<UseDeed>,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static OBJECTS: Cell<[usize; THINGS]> = const { Cell::new([0; THINGS]) };
}

fn with<R>(change: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| change(scene.as_mut().expect("there is a scene")))
}

fn key(number: u64) -> ReferenceKey {
    KeyData::from_ffi(number | 1 << 32).into()
}

fn number(key: impl Key) -> u64 {
    key.data().as_ffi() & 0xffff_ffff
}

fn handle(key: Option<ReferenceKey>) -> u32 {
    key.map_or(0, number) as u32
}

/// The game's object of something, for who lets go of it afterwards.
fn held(number: u32) -> usize {
    if number == 0 {
        return 0;
    }
    let object = OBJECTS.get()[number as usize];
    // SAFETY: one of our objects, which has its count there.
    unsafe { *((object + 0x28) as *mut u32) += 1 };
    object
}

fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the game gives one of its objects, which has this field.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

fn write<T>(place: *mut T, value: T) -> *mut T {
    // SAFETY: the game passes a place for a value of this kind.
    unsafe { place.write_unaligned(value) };
    place
}

fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

impl Uses for Scene {
    fn used(&self, thing: ReferenceKey) -> Used {
        self.things[number(thing) as usize]
    }

    fn mark_place(&mut self) -> Option<ReferenceKey> {
        self.has_place.then(|| key(PLACE))
    }

    fn act(&mut self, deed: UseDeed) -> bool {
        self.deeds.push(deed);
        matches!(deed, UseDeed::Use { .. }) && chance(&mut self.random, 0.6)
    }
}

/// What the game calls. A thing and what hangs on it have their number at 0x10, and the player has 0.
mod calls {
    use super::*;

    fn used(object: usize) -> Used {
        with(|scene| scene.things[get::<u32>(object, 0x10) as usize])
    }

    fn thing(object: usize) -> ReferenceKey {
        key(u64::from(get::<u32>(object, 0x10)))
    }

    fn act(deed: UseDeed) -> bool {
        with(|scene| scene.act(deed))
    }

    pub extern "win64" fn resolve(handle: *const u32, place: *mut usize) -> *mut usize {
        // SAFETY: the game passes a handle.
        write(place, held(unsafe { *handle }))
    }

    pub extern "win64" fn picked(_: usize, place: *mut u32) -> *mut u32 {
        write(place, with(|scene| handle(scene.user.picked)))
    }

    pub extern "win64" fn busy_with(_: usize, place: *mut u32) -> *mut u32 {
        write(place, with(|scene| handle(scene.user.busy_with)))
    }

    pub extern "win64" fn seat(_: usize, place: *mut u32) -> *mut u32 {
        write(place, with(|scene| handle(scene.user.seat)))
    }

    pub extern "win64" fn place(_: usize, place: *mut u32) -> *mut u32 {
        write(place, with(|scene| handle(scene.mark_place())))
    }

    pub extern "win64" fn sound_by_name(name: *const u8) {
        // SAFETY: the name of a sound.
        assert_eq!(unsafe { text(name) }, "UIVATSNoTarget");
        act(UseDeed::SoundNothing);
    }

    pub extern "win64" fn own(object: usize, owner: usize) {
        assert_eq!(owner, 0x77);
        act(UseDeed::Own(thing(object)));
    }

    pub extern "win64" fn npc() -> usize {
        0x77
    }

    pub extern "win64" fn is_blocked(object: usize) -> bool {
        used(object).is_blocked
    }

    pub extern "win64" fn is_furniture(object: usize) -> bool {
        // Every other thing is a mount, which is asked for in its own fields.
        used(object).needs_animation && get::<u8>(object, 0x1a) != 0x41
    }

    pub extern "win64" fn begin_list(length: *mut u32) {
        write(length, 0);
    }

    pub extern "win64" fn race() -> usize {
        if with(|scene| scene.user.has_power_armor) { POWER_ARMOR } else { OWN }
    }

    pub extern "win64" fn power_armor() -> usize {
        POWER_ARMOR
    }

    pub const OWN: usize = 0x100;
    const POWER_ARMOR: usize = 0x200;

    #[expect(clippy::too_many_arguments, reason = "the game's function has them")]
    pub extern "win64" fn animations(
        race: usize,
        _: u32,
        _: bool,
        _: u32,
        _: u32,
        _: usize,
        object: usize,
        _: usize,
        list: usize,
    ) {
        let used = used(object);
        let is_found = if race == self::race() { used.has_animation } else { used.has_other_animation };
        write((list + 0x18) as *mut u32, u32::from(is_found));
    }

    pub extern "win64" fn set_flag(object: usize, flag: u32, is_on: bool) {
        assert_eq!(flag, 1);
        act(UseDeed::Mark(thing(object), is_on));
    }

    pub extern "win64" fn flag(object: usize, flag: u32) -> bool {
        match flag {
            8 => used(object).is_meant_to_fail,
            2 => used(object).is_in_use,
            other => panic!("{other}"),
        }
    }

    pub extern "win64" fn tell(line: *const u8) {
        // SAFETY: the text of a setting.
        let line = unsafe { text(line) };
        act(UseDeed::Tell(match line.as_str() {
            "This object cannot be activated right now." => Refusal::Fails,
            "You must be in Power Armor to use this." => Refusal::NeedsPowerArmor,
            "You can't do that while in Power Armor." => Refusal::NotInPowerArmor,
            other => panic!("{other}"),
        }));
    }

    pub extern "win64" fn opens_elsewhere(object: usize, place: *mut u32) -> *mut u32 {
        write(place, u32::from(used(object).opens_elsewhere))
    }

    pub extern "win64" fn count(object: usize) -> i16 {
        used(object).count
    }

    #[expect(clippy::too_many_arguments, reason = "the game's function has them")]
    pub extern "win64" fn activate(
        object: usize,
        user: usize,
        what: usize,
        count: i32,
        is_default_only: bool,
        is_script: bool,
        is_held: bool,
    ) -> bool {
        assert_eq!((user, what, is_default_only, is_script), (OBJECTS.get()[0], 0, false, false));
        act(UseDeed::Use { thing: thing(object), count: count as i16, is_held })
    }

    pub extern "win64" fn way(object: usize) -> usize {
        thread_local! {
            static WAY: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
        }
        let Some(way) = used(object).way else { return 0 };
        WAY.set(match way {
            Way::Loaded => [1, 1],
            Way::Unloaded => [0, 1],
            Way::Nowhere => [0, 0],
        });
        WAY.with(|way| way.as_ptr().addr())
    }

    pub extern "win64" fn wait(player: usize, _: usize, controls: u32) {
        assert_eq!(controls, 0x924);
        act(UseDeed::Wait(get(player, 0xa1c)));
    }

    pub extern "win64" fn is_close(_: usize, object: usize) -> bool {
        used(object).is_close
    }

    pub extern "win64" fn scene(object: usize) -> usize {
        object
    }

    pub extern "win64" fn shows_dialogue(object: usize) -> bool {
        let shows = used(object).shows_dialogue;
        if shows {
            act(UseDeed::Show(thing(object)));
        }
        shows
    }

    pub extern "win64" fn noise(level: u32) -> u32 {
        level
    }

    pub extern "win64" fn make_noise(_: usize, level: u32) {
        act(UseDeed::MakeNoise {
            is_quiet: match level {
                2 => true,
                4 => false,
                other => panic!("{other}"),
            },
        });
    }

    pub extern "win64" fn refuse() {
        act(UseDeed::SoundRefused);
    }

    pub extern "win64" fn may_use(_: usize, what: u32) -> bool {
        assert_eq!(what, 4);
        with(|scene| scene.user.may_use)
    }

    pub extern "win64" fn is_view(_: usize, view: u32) -> bool {
        assert_eq!(view, 5);
        with(|scene| scene.user.changes_view)
    }

    pub extern "win64" fn is_playing() -> bool {
        false
    }

    pub extern "win64" fn play() {
        act(UseDeed::SoundRefusedOnce);
    }

    // Choices.

    thread_local! {
        pub static CHOICES: RefCell<Choices<usize>> = RefCell::default();
        pub static PRESSED: Cell<Option<Choice<usize>>> = const { Cell::new(None) };
        pub static IS_ASKED: Cell<bool> = const { Cell::new(false) };
        pub static LINE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    /// Perks add what they know, or change a text.
    pub extern "win64" fn perks(kind: u32, _: usize, _: usize, list: usize, _: usize, replaces: *mut f32) {
        match kind {
            0x51 => {}
            0xe => {
                IS_ASKED.set(true);
                CHOICES.with_borrow(|choices| {
                    write((list + 0x8) as *mut usize, choices.added.as_ptr().addr());
                    write((list + 0x28) as *mut u32, choices.added.len() as u32);
                    write(replaces, if choices.replaces_use { 1.0 } else { 0.0 });
                });
            }
            other => panic!("{other}"),
        }
    }

    pub extern "win64" fn prompt(_: usize, place: usize) {
        LINE.with_borrow_mut(|line| {
            line.push('\0');
            write(place as *mut usize, line.as_ptr().addr());
            write((place + 8) as *mut u16, line.len() as u16 - 1);
        });
    }

    /// Takes over a text, which is enough to read it.
    pub extern "win64" fn set_text(place: *mut usize, text: usize) {
        write(place, text);
    }

    /// The text of a choice is where it has its text.
    pub extern "win64" fn label(place: usize) -> usize {
        place
    }

    pub extern "win64" fn no_instance(place: *mut [usize; 2]) {
        write(place, [0; 2]);
    }

    pub extern "win64" fn uses() -> bool {
        PRESSED.set(Some(Choice::Use));
        true
    }

    /// A perk's script hears of it.
    pub extern "win64" fn runs(perk: u32, entry: u16) {
        CHOICES.with_borrow(|choices| {
            let index = choices.added.iter().position(|&choice| get::<u16>(choice, 0x10) == entry);
            assert_eq!(perk, 0x99);
            PRESSED.set(index.map(Choice::Added));
        });
    }

    pub extern "win64" fn casts(_: usize, spell: usize) {
        CHOICES.with_borrow(|choices| {
            let index = choices.added.iter().position(|&choice| get::<usize>(choice, 0x20) == spell);
            assert!(PRESSED.get().is_none_or(|pressed| Some(pressed) == index.map(Choice::Added)));
            PRESSED.set(index.map(Choice::Added));
        });
    }
}

/// Runs `action` while the game calls these functions instead of its own.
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

fn some_user(random: &mut Random) -> User {
    let mut thing = |part| {
        let is_there = chance(random, part);
        let number = random.between(1.0, 5.99) as u64;
        is_there.then(|| key(number))
    };
    let (picked, busy_with, held, seat) = (thing(0.7), thing(0.5), thing(0.3), thing(0.7));
    let mut is = |part| chance(random, part);
    User {
        picked,
        busy_with,
        held,
        seat,
        commands: is(0.3),
        has_power_armor: is(0.4),
        is_sneaking: is(0.5),
        is_busy: is(0.1),
        is_led: is(0.2),
        is_held_still: is(0.1),
        is_blocked: is(0.1),
        has_menu: is(0.1),
        may_use: is(0.8),
        changes_view: is(0.1),
    }
}

fn some_thing(random: &mut Random) -> Used {
    let count = random.between(-3.0, 300.0) as i16;
    let way = random.between(0.0, 6.0) as usize;
    let mut is = |part| chance(random, part);
    Used {
        is_blocked: is(0.1),
        needs_animation: is(0.6),
        has_animation: is(0.4),
        has_other_animation: is(0.6),
        is_meant_to_fail: is(0.2),
        opens_elsewhere: is(0.1),
        is_in_use: is(0.1),
        is_close: is(0.5),
        count,
        way: [Some(Way::Loaded), Some(Way::Unloaded), Some(Way::Nowhere)].get(way).copied().flatten(),
        shows_dialogue: is(0.3),
    }
}

/// Makes the objects of the game once: the player and the things.
fn make_objects(game: &Game) -> [Box<Memory>; THINGS] {
    let mut functions = [nothing as *const c_void; 0x140];
    functions[0x2e0 / 8] = calls::scene as *const c_void;
    functions[0x488 / 8] = calls::race as *const c_void;
    let functions = Box::leak(Box::new(functions)).as_ptr().addr();
    let base = Box::leak(Memory::new());
    let things: [Box<Memory>; THINGS] = std::array::from_fn(|index| {
        let mut thing = Memory::new();
        let address = thing.address();
        thing.set(0, functions);
        thing.set(0x10, index as u32);
        // Nobody lets go of it for the last time.
        thing.set(0x28, 0x10_0200u32);
        thing.set(0x1a, if index % 2 == 0 { 0x41u8 } else { 0x40 });
        thing.set(0xe0, base.address());
        // What hangs on it is asked by the same number.
        thing.set(0x100, address);
        thing.set(0x418, calls::OWN);
        thing
    });
    // Doors are the only things that lead somewhere.
    base.set(0x1a, 0x20u8);
    OBJECTS.set(std::array::from_fn(|index| things[index].address()));
    let other = Box::leak(Memory::new()).address();
    // SAFETY: the game keeps the address of each there, and the handle of nobody.
    unsafe {
        *game.global::<usize>(PLAYER) = things[0].address();
        *game.global::<usize>(UI) = other;
        *game.global::<usize>(CONTROLS) = other + 0x1000;
        *game.global::<u32>(0x1_438c_ce04) = 0;
        *game.global::<f32>(CLOCK) = 0.0;
    }
    things
}

#[test]
#[ignore = "needs the game's executable"]
fn things_are_used_alike() {
    use calls::*;

    let replaced: [(usize, *const c_void); 46] = [
        (0x1_409d_ddf0, picked as *const c_void),
        (0x1_4002_3740, resolve as *const c_void),
        (0x1_4000_ab60, resolve as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_40eb_6810, place as *const c_void),
        (0x1_40e0_f990, busy_with as *const c_void),
        (0x1_412b_e320, sound_by_name as *const c_void),
        (0x1_40da_4320, npc as *const c_void),
        (0x1_4047_f0e0, own as *const c_void),
        (0x1_4040_c6d0, is_blocked as *const c_void),
        (0x1_4047_c9a0, is_furniture as *const c_void),
        (0x1_41b1_0d00, begin_list as *const c_void),
        (0x1_41b1_0d50, nothing as *const c_void),
        (0x1_41b1_14b0, nothing as *const c_void),
        (0x1_41b1_0fc0, nothing as *const c_void),
        (0x1_405a_a0f0, nothing as *const c_void),
        (0x1_4031_52e0, nothing as *const c_void),
        (0x1_40d7_4630, nothing as *const c_void),
        (0x1_401e_2c10, power_armor as *const c_void),
        (0x1_4019_9140, animations as *const c_void),
        (0x1_4009_83b0, set_flag as *const c_void),
        (0x1_4009_8530, flag as *const c_void),
        (0x1_40ae_1e90, tell as *const c_void),
        (0x1_4008_f460, opens_elsewhere as *const c_void),
        (0x1_4008_b350, count as *const c_void),
        (0x1_4040_c750, activate as *const c_void),
        (0x1_4047_fc20, way as *const c_void),
        (0x1_403f_7520, wait as *const c_void),
        (0x1_40eb_71f0, is_close as *const c_void),
        (0x1_402c_2150, shows_dialogue as *const c_void),
        (0x1_4065_cb60, noise as *const c_void),
        (0x1_40da_6df0, make_noise as *const c_void),
        (0x1_412b_e3f0, refuse as *const c_void),
        (0x1_40c8_e910, nothing as *const c_void),
        (0x1_41b2_0ce0, may_use as *const c_void),
        (0x1_4124_e7f0, is_view as *const c_void),
        (0x1_40e7_5370, seat as *const c_void),
        (0x1_4008_b4f0, nothing as *const c_void),
        (0x1_41ac_81f0, nothing as *const c_void),
        (0x1_41ac_9a70, nothing as *const c_void),
        (0x1_41ac_a5d0, nothing as *const c_void),
        (0x1_41ac_8150, is_playing as *const c_void),
        (0x1_41ac_8040, play as *const c_void),
        (0x1_4008_75f0, nothing as *const c_void),
        (0x1_40e2_3070, nothing as *const c_void),
        (0x1_4002_4370, nothing as *const c_void),
    ];
    let mut game = game();
    let settings: UseSettings = game.settings(0);
    let compare = |game: &Game| {
        let mut things = make_objects(game);
        // SAFETY: the signatures of these functions, and places in the game's data.
        let (use_picked, go_on, get_up, ui, controls, shown) = unsafe {
            (
                game.function::<extern "win64" fn(usize) -> bool>(0x1_40ea_cf30),
                game.function::<extern "win64" fn(usize)>(0x1_40ea_d060),
                game.function::<extern "win64" fn(usize) -> bool>(0x1_40eb_dd20),
                *game.global::<usize>(UI),
                *game.global::<usize>(CONTROLS),
                game.global::<usize>(SHOWN),
            )
        };
        let mut random = Random::new(21);
        let mut seen = [0; 16];
        for case in 0..60_000 {
            let scene = Scene {
                random: Random::new(case),
                user: some_user(&mut random),
                things: std::array::from_fn(|_| some_thing(&mut random)),
                has_place: chance(&mut random, 0.8),
                deeds: Vec::new(),
            };
            let user = scene.user;
            let player = &mut things[0];
            player.set(0x134, u32::from(user.is_busy) << 18 | u32::from(user.is_sneaking) << 11);
            player.set(0xdfe, u8::from(user.is_led) << 1);
            player.set(0xa5c, handle(user.held));
            player.set(0xb1c, u32::from(user.commands));
            player.set(0x2d0, u32::from(user.is_held_still) << 31);
            for (index, thing) in things.iter_mut().enumerate().skip(1) {
                thing.set(0x43c, u32::from(scene.things[index].needs_animation) << 1);
            }
            // SAFETY: fields of objects of ours.
            unsafe {
                *((ui + 0x1e0) as *mut u32) = u32::from(user.has_menu);
                *((controls + 0x8a) as *mut bool) = user.is_blocked;
                *shown = 0;
            }

            let mut ours = scene.clone();
            SCENE.set(Some(scene));
            let player = things[0].address();
            let (result, expected) = match case % 4 {
                0 => {
                    user.go_on(&mut ours);
                    go_on(player);
                    (false, false)
                }
                1 => (user.get_up(&mut ours), get_up(player)),
                _ => (user.use_picked(&mut ours, &settings), use_picked(player)),
            };
            let original = with(|scene| std::mem::take(&mut scene.deeds));
            assert_eq!(ours.deeds, original, "case {case}: {user:?}, {:?}", ours.things);
            assert_eq!(result, expected, "case {case}: {user:?}, {:?}", ours.things);
            let last = original.iter().rev().find_map(|deed| match deed {
                UseDeed::Show(thing) => Some(things[number(*thing) as usize].address()),
                _ => None,
            });
            // SAFETY: as above.
            assert_eq!(unsafe { *shown }, last.unwrap_or(0));
            for deed in original {
                seen[match deed {
                    UseDeed::Own(_) => 0,
                    UseDeed::Mark(_, is_on) => 1 + usize::from(is_on),
                    UseDeed::Tell(refusal) => 3 + refusal as usize,
                    UseDeed::Use { is_held, .. } => 6 + usize::from(is_held),
                    UseDeed::Wait(_) => 8,
                    UseDeed::Show(_) => 9,
                    UseDeed::MakeNoise { is_quiet } => 10 + usize::from(is_quiet),
                    UseDeed::SoundRefused => 12,
                    UseDeed::SoundRefusedOnce => 13,
                    UseDeed::SoundNothing => 14,
                }] += 1;
            }
        }
        assert!(seen[..15].iter().all(|&count| count > 100), "{seen:?}");
    };
    with_replaced(&mut game, &replaced, compare);
}

#[test]
#[ignore = "needs the game's executable"]
fn buttons_offer_the_same_choices() {
    use calls::*;

    let replaced: [(usize, *const c_void); 14] = [
        (0x1_409d_ddf0, picked as *const c_void),
        (0x1_4000_ac90, resolve as *const c_void),
        (0x1_4002_3740, resolve as *const c_void),
        (0x1_41b1_1be0, nothing as *const c_void),
        (0x1_40eb_71f0, is_close as *const c_void),
        (0x1_402f_7b50, no_instance as *const c_void),
        (0x1_4056_0d00, perks as *const c_void),
        (0x1_4040_bb30, prompt as *const c_void),
        (0x1_4004_4040, set_text as *const c_void),
        (0x1_401b_2e10, label as *const c_void),
        (0x1_4008_b350, count as *const c_void),
        (0x1_4040_c750, uses as *const c_void),
        (0x1_4043_6d00, runs as *const c_void),
        (0x1_4040_2290, casts as *const c_void),
    ];
    const LINES: [&str; 6] = ["", "TALK", "Somebody\nTALK", "a\nb\nc", "ends\n", "\nbegins"];

    let mut game = game();
    let compare = |game: &Game| {
        let mut things = make_objects(game);
        // SAFETY: the signatures of these functions.
        let (update, show, press) = unsafe {
            (
                game.function::<extern "win64" fn(usize, *const u32)>(0x1_4083_2870),
                game.function::<extern "win64" fn(usize, u32, *mut usize)>(0x1_4083_29a0),
                game.function::<extern "win64" fn(usize, u32)>(0x1_4083_2b40),
            )
        };
        let perk = Box::leak(Memory::new());
        perk.set(0x14, 0x99u32);
        // Each choice has a number that scripts know, and a spell. One of the two can be missing.
        let choices: Vec<_> = (0..4usize)
            .map(|index| {
                let choice = Box::leak(Memory::new());
                choice.set(8, perk.address());
                choice.set(0x10, if index == 2 { u16::MAX } else { index as u16 });
                choice.set(0x20, if index == 1 { 0 } else { 0x1000 + index });
                choice.address()
            })
            .collect();
        // The text that the game shows, and who answers for it.
        let mut shown = [0usize; 8];
        let mut random = Random::new(22);
        for case in 0..20_000 {
            let mut is = |part| chance(&mut random, part);
            let (commands, is_companion, is_close, replaces_use) = (is(0.5), is(0.3), is(0.5), is(0.4));
            let count = random.between(0.0, 4.99) as usize;
            let all = Choices { added: choices[..count].to_vec(), replaces_use };
            let used = Used { is_close, ..Used::default() };
            SCENE.set(Some(Scene {
                random: Random::new(case),
                user: User { picked: Some(key(2)), ..User::default() },
                things: [used; THINGS],
                has_place: false,
                deeds: Vec::new(),
            }));
            things[0].set(
                0xb1c,
                if !commands {
                    0u32
                } else if is_companion {
                    2
                } else {
                    3
                },
            );
            let mut listener = Memory::new();
            listener.set(0x8, 0x100u32);
            // Choices for the thing before.
            listener.set(0x18, choices.as_ptr());
            listener.set(0x40, 5.0f32);
            listener.set(0x38, 1u32);
            CHOICES.set(all.clone());
            IS_ASKED.set(false);

            update(listener.address(), &2);
            let is_asked = Choices::<usize>::are_there(commands, is_companion, is_close);
            assert_eq!(is_asked, IS_ASKED.get());
            let ours = if is_asked { all } else { Choices::default() };

            for button in 0..6 {
                let line = LINES[random.between(0.0, 5.99) as usize];
                LINE.set(line.to_owned());
                shown.fill(0);
                show(listener.address(), button as u32, shown.as_mut_ptr());
                let choice = ours.shown(button);
                match choice {
                    None => assert_eq!(shown[0], 0),
                    Some(Choice::Added(choice)) => assert_eq!(shown[0], choice + 0x18),
                    // SAFETY: the text that our function made.
                    Some(Choice::Use) => assert_eq!(unsafe { text(shown[0] as *const u8) }, last_line(line)),
                }
                // The listener answers for the button then.
                assert_eq!(shown[2], if choice.is_some() { listener.address() } else { 0 });

                PRESSED.set(None);
                press(listener.address(), button as u32);
                let pressed = ours.pressed(button).map(|choice| match choice {
                    Choice::Use => Choice::Use,
                    Choice::Added(choice) => {
                        Choice::Added(choices.iter().position(|other| other == choice).expect("one of them"))
                    }
                });
                assert_eq!(pressed, PRESSED.get(), "case {case}, button {button}: {ours:?}");
            }
        }
    };
    with_replaced(&mut game, &replaced, compare);
}
