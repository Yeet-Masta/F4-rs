//! The scene as the game sees it. Its own code for the use of magic runs, and functions that answer for the rest.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, Once, PoisonError},
};

use f4_ai::combat::{
    board::{Board, Key, keys},
    magic::{Progress, With},
    weapons::magic::{Caster, Vessel},
};
use f4_forms::FormId;
use f4_oracle::{game::Game, records::GameForm};
use f4_world::time::{Clock, Timer};
use glam::Vec3;

use super::{
    ours::STAFF,
    scene::{ME, PEOPLE, note, number_of, scene},
    stage::{Actor, Object, set_player},
};
use crate::world::virtual_function;

/// Calls a function of the game.
macro_rules! call {
    ($address:expr, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {{
        let address: usize = $address;
        // SAFETY: the game is loaded at the addresses that it was built for, and the signature was compared with what
        // the original's callers pass.
        unsafe {
            std::mem::transmute::<*const std::ffi::c_void, unsafe extern "win64" fn($($type),*) $(-> $result)?>(
                std::ptr::with_exposed_provenance::<std::ffi::c_void>(address),
            )($($argument),*)
        }
    }};
}
pub(super) use call;

pub fn read<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the callers give places of objects that are there.
    unsafe { GameForm { address }.get(offset) }
}

pub fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: as above.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Where things are that stand-ins give to the game or get from it. They belong to [`Theirs`].
#[derive(Default)]
struct Places {
    people: Vec<usize>,
    /// What casts for each of them, from each source.
    casters: Vec<[usize; 4]>,
    /// The lists of what works on each of them.
    effects: Vec<usize>,
    /// The item that the trees use, as they get it: the place of a pointer to it.
    item: usize,
    attack: usize,
    aim: usize,
}

static PLACES: Mutex<Places> =
    Mutex::new(Places { people: Vec::new(), casters: Vec::new(), effects: Vec::new(), item: 0, attack: 0, aim: 0 });

fn places<R>(action: impl FnOnce(&mut Places) -> R) -> R {
    action(&mut PLACES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// How much memory somebody has.
const SIZE: usize = 0xe00;

/// Where somebody is.
pub fn person(place: usize) -> usize {
    places(|places| places.people[place])
}

/// The item of the case.
pub fn item_in_hands() -> usize {
    places(|places| if places.item == 0 { 0 } else { read(places.item, 0) })
}

/// The aim that a caster has after loading.
pub fn kept_aim() -> usize {
    places(|places| places.aim)
}

/// Sets that aim.
pub fn keep_aim(aim: usize) {
    places(|places| places.aim = aim);
}

/// Makes another aim that is the same, for a machine that begins with a save. The one before still has its own.
pub fn copy_aim() {
    const SIZE: usize = 0xd0;
    let aim = kept_aim();
    if aim != 0 {
        let mut copy = Object::new(SIZE);
        copy.set(0, read::<[u8; SIZE]>(aim, 0));
        copy.set(8, 0_u32);
        keep_aim(copy.address());
        std::mem::forget(copy);
    }
}

/// Who is at an address, or has a part there, if it is anybody.
pub fn person_at(address: usize) -> Option<usize> {
    places(|places| places.people.iter().position(|&person| (person..person + SIZE).contains(&address)))
}

/// The same for what has to be somebody, or 0 for nobody.
pub fn whom(address: usize) -> Option<usize> {
    (address != 0).then(|| person_at(address).expect("somebody of the scene"))
}

fn who(address: usize) -> usize {
    whom(address).expect("somebody")
}

/// The number of a form.
fn id(address: usize) -> FormId {
    FormId(read(address, 0x14))
}

fn point(address: usize) -> Vec3 {
    Vec3::from_array(read(address, 0))
}

/// Where an object that casts has how far it is with that.
const PROGRESS: usize = 0x30;

/// Who casts with an object, and from which source.
fn caster_at(address: usize) -> (usize, usize) {
    let found = places(|places| {
        places.casters.iter().enumerate().find_map(|(person, casters)| {
            casters.iter().position(|&caster| caster == address).map(|source| (person, source))
        })
    });
    found.expect("a caster of the scene")
}

// What the game calls instead of its own functions. The names are those of the scene.
mod answers {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    // Magic.
    pub extern "win64" fn conditions(effect: usize, target: usize, _caster: usize) -> bool {
        let (effect, target) = (id(effect), whom(target));
        scene(|scene| scene.suits(effect, target, 0))
    }
    pub extern "win64" fn archetype_agrees(effect: usize, arguments: &usize) -> bool {
        /// Where an effect has its record.
        const BASE: usize = 0x10;
        let (effect, target) = (id(read(effect, BASE)), whom(*arguments));
        scene(|scene| scene.suits(effect, target, 1))
    }
    pub extern "win64" fn purse(magic: usize, source: u32) -> usize {
        let magic = id(magic);
        scene(|scene| scene.purse(magic, source).map_or(0, |value| scene.book.address(value)))
    }
    pub extern "win64" fn is_paid_while_held(magic: usize, source: u32) -> bool {
        assert_eq!(source, 0);
        let magic = id(magic);
        scene(|scene| scene.is_paid_while_held(magic))
    }
    pub extern "win64" fn cost(magic: usize, person: usize) -> f32 {
        assert_eq!(who(person), ME);
        let magic = id(magic);
        scene(|scene| scene.cost(magic))
    }
    pub extern "win64" fn cost_for_both(person: usize, cost: f32) -> f32 {
        assert_eq!(who(person), ME);
        cost * 2.5
    }
    pub extern "win64" fn current_cost(caster: usize) -> f32 {
        let (_, source) = caster_at(caster);
        scene(|scene| scene.number("cost now", [0.0, 50.0], source))
    }
    pub extern "win64" fn let_through(target: usize, magic: usize, effect: usize, _: usize) -> f32 {
        let (person, magic, effect) = (who(target), id(magic), id(read(effect, 0x10)));
        scene(|scene| scene.let_through(person, magic, effect))
    }
    pub extern "win64" fn effects(target: usize) -> usize {
        let person = who(target);
        places(|places| places.effects[person])
    }

    // Values.
    pub extern "win64" fn value(person: usize, value: usize) -> f32 {
        let (person, value) = (who(person), id(value));
        scene(|scene| scene.value(person, value))
    }
    pub extern "win64" fn base_value(person: usize, value: usize) -> f32 {
        let (person, value) = (who(person), id(value));
        scene(|scene| scene.base_value(person, value))
    }
    pub extern "win64" fn part(person: usize, value: usize) -> f32 {
        let (person, value) = (who(person), id(value));
        scene(|scene| scene.part(person, value))
    }
    pub extern "win64" fn offense(person: usize) -> f32 {
        assert_eq!(who(person), ME);
        scene(|scene| scene.temper()[0])
    }
    pub extern "win64" fn defense(person: usize) -> f32 {
        assert_eq!(who(person), ME);
        scene(|scene| scene.temper()[1])
    }

    // People.
    macro_rules! questions {
        ($($name:ident = $question:literal),* $(,)?) => {$(
            pub extern "win64" fn $name(person: usize) -> bool {
                let person = who(person);
                scene(|scene| scene.is($question, person))
            }
        )*};
    }
    questions! {
        is_crippled = "crippled", can_be_woken = "woken", can_be_disarmed = "disarmed", is_attacking = "attacking",
        is_striking = "striking", is_shooting = "shooting", is_blocking = "blocking", is_casting = "casting",
        fights_hand_to_hand = "hands", is_dark = "dark", casts_with_both = "both", starts_action = "starts",
        is_moved = "moved",
    }
    pub extern "win64" fn is_engaged(_state: usize) -> bool {
        scene(|scene| scene.is("engaged", ME))
    }
    pub extern "win64" fn can_reach(_controller: usize, range: f32) -> bool {
        scene(|scene| scene.yes("reach", 0.8, range.to_bits()))
    }
    pub extern "win64" fn level(person: usize) -> u16 {
        let person = who(person);
        scene(|scene| scene.level(person))
    }
    pub extern "win64" fn height(person: usize) -> f32 {
        let person = who(person);
        scene(|scene| scene.height(person))
    }
    pub extern "win64" fn handle(person: usize, place: &mut u32) -> &mut u32 {
        *place = who(person) as u32 + 1;
        place
    }
    /// Only the player and those who fly say that they are projectiles, and any address does.
    pub extern "win64" fn projectile(person: usize) -> usize {
        let person = who(person);
        scene(|scene| scene.flies(person)).into()
    }

    // Places.
    pub extern "win64" fn distance_squared(one: usize, other: usize) -> f32 {
        // The game gives this for nobody, too.
        let (Some(one), Some(other)) = (whom(one), whom(other)) else { return f32::MAX };
        scene(|scene| scene.distance_squared((one, other)))
    }
    pub extern "win64" fn distance_squared_to(person: usize, place: usize) -> f32 {
        let (person, place) = (who(person), super::super::scene::bits(point(place)));
        scene(|scene| scene.distance_squared((person, place)))
    }
    pub extern "win64" fn extents(one: usize, other: usize) -> f32 {
        let (Some(one), Some(other)) = (whom(one), whom(other)) else { return 0.0 };
        scene(|scene| scene.extents(one, other))
    }
    pub extern "win64" fn blast_reaches(place: usize, person: usize) -> bool {
        let (place, person) = (super::super::scene::bits(point(place)), who(person));
        scene(|scene| scene.yes("blast", 0.6, (place, person)))
    }
    pub extern "win64" fn faces(person: usize, place: usize, cone: f32) -> bool {
        let (person, place) = (who(person), point(place));
        scene(|scene| scene.faces(person, place, cone))
    }
    /// The heading of somebody is their number here, by which the next function knows them.
    pub extern "win64" fn heading(person: usize) -> f32 {
        who(person) as f32
    }
    pub extern "win64" fn is_in_arc(from: usize, to: usize, heading: f32, arc: f32) -> bool {
        let person = heading as usize;
        let places = [from, to].map(point);
        scene(|scene| {
            assert_eq!(places, [scene.place(person), scene.place(ME)]);
            scene.aims(person, arc)
        })
    }

    // Attacks.
    fn range_with(attacker: usize, victim: usize, with: With) -> f32 {
        let (Some(attacker), Some(victim)) = (whom(attacker), whom(victim)) else { return 0.0 };
        scene(|scene| scene.range(attacker, victim, with))
    }
    pub extern "win64" fn range(attacker: usize, victim: usize) -> f32 {
        range_with(attacker, victim, With::Anything)
    }
    pub extern "win64" fn melee_range(attacker: usize, victim: usize) -> f32 {
        range_with(attacker, victim, With::MeleeWeapons)
    }
    pub extern "win64" fn weapon_range(attacker: usize, victim: usize) -> f32 {
        range_with(attacker, victim, With::Weapons)
    }
    pub extern "win64" fn item_range(attacker: usize, victim: usize) -> f32 {
        range_with(attacker, victim, With::Items)
    }
    pub extern "win64" fn wanted_range(attacker: usize, victim: usize) -> f32 {
        // The game does not survive that question about nobody.
        let Some(attacker) = whom(attacker) else { return f32::MAX };
        let victim = who(victim);
        scene(|scene| scene.wanted_range(attacker, victim))
    }
    pub extern "win64" fn is_in_range(attacker: usize, victim: usize, margin: f32) -> bool {
        let (Some(attacker), victim) = (whom(attacker), who(victim)) else { return false };
        scene(|scene| scene.is_in_range(attacker, victim, margin))
    }
    pub extern "win64" fn flight_range(projectile: usize, speed: f32) -> f32 {
        assert_eq!(speed, 0.0);
        let projectile = id(projectile);
        scene(|scene| scene.flight_range(projectile))
    }
    pub extern "win64" fn attack(_person: usize) -> usize {
        places(|places| places.attack)
    }
    pub extern "win64" fn strikes_at(attacker: usize, victim: usize, _attack: usize, part: f32) -> bool {
        assert_eq!((who(victim), part), (ME, 1.0));
        let attacker = who(attacker);
        scene(|scene| scene.is("strikes at", attacker))
    }
    /// What somebody holds.
    pub extern "win64" fn arms(process: usize) -> usize {
        read(process, 0)
    }
    pub extern "win64" fn score(_inventory: usize, weapon: usize, ammo: usize) -> f32 {
        assert_eq!(ammo, 0);
        let weapon = id(read(weapon, 0));
        scene(|scene| scene.number("score", [99_950.0, 100_200.0], weapon.0))
    }
    pub extern "win64" fn best_score(_inventory: usize, category: u32) -> f32 {
        assert_eq!(category, 0);
        scene(|scene| scene.arms().3)
    }
    pub extern "win64" fn weapon_reach(_person: usize, weapon: usize, _ammo: usize) -> f32 {
        let weapon = id(read(weapon, 0));
        scene(|scene| scene.number("weapon", [0.0, 1500.0], weapon.0))
    }

    // Casting.
    pub extern "win64" fn source_of_slot(_person: usize, _slot: usize) -> u32 {
        scene(|scene| scene.source()) as u32
    }
    pub extern "win64" fn caster(person: usize, source: u32) -> usize {
        let person = who(person);
        places(|places| places.casters[person][source as usize])
    }
    pub extern "win64" fn source_of_caster(caster: usize) -> u32 {
        caster_at(caster).1 as u32
    }
    pub extern "win64" fn can_cast(person: usize, source: u32) -> bool {
        assert_eq!(who(person), ME);
        scene(|scene| scene.yes("can cast", 0.9, source as usize))
    }
    fn begins(caster: usize, source: usize) -> bool {
        let begins = scene(|scene| scene.begin_cast(source));
        if begins {
            write(caster, PROGRESS, Progress::Charging);
        }
        begins
    }
    pub extern "win64" fn begin_cast(caster: usize, magic: usize, target: usize, _: bool) -> bool {
        let (magic, target) = (id(magic), whom(target));
        let (_, source) = caster_at(caster);
        note(("cast", source, magic, target));
        begins(caster, source)
    }
    pub extern "win64" fn begin_cast_with_both(person: usize, target: usize) -> bool {
        assert_eq!(who(person), ME);
        note(("both", whom(target)));
        let left = places(|places| places.casters[ME][0]);
        begins(left, 0)
    }
    pub extern "win64" fn cast_at_once(person: usize, magic: usize, target: usize, _: usize) {
        assert_eq!(who(person), ME);
        note(("at once", id(magic), whom(target)));
    }
    pub extern "win64" fn release(caster: usize) {
        note(("release", caster_at(caster).1));
    }
    pub extern "win64" fn interrupt(caster: usize, _: bool) {
        note(("interrupt", caster_at(caster).1));
    }
    pub extern "win64" fn has_release_time() -> bool {
        scene(|scene| scene.yes("release time", 0.7, ()))
    }
    pub extern "win64" fn release_time(_animation: usize, _event: usize, time: &mut f32) -> bool {
        *time = scene(|scene| scene.number("release after", [0.1, 1.0], ()));
        true
    }

    // Aims. They are made by the game's own constructor.
    pub extern "win64" fn projectile_speed() -> f32 {
        1234.0
    }
    pub extern "win64" fn is_aim_in_range(_aim: usize) -> bool {
        scene(|scene| scene.yes("aim in range", 0.9, ()))
    }
    pub extern "win64" fn can_aim_hit(_aim: usize, arc: f32) -> bool {
        scene(|scene| scene.yes("aim hits", 0.8, arc.to_bits()))
    }
    /// Every new aim is brought up to date once, so this knows the newest one.
    pub extern "win64" fn update_aim(aim: usize) {
        keep_aim(aim);
        note(("update aim", aim_of(aim)));
    }
    /// The destructor. The memory of the aim stays.
    pub extern "win64" fn remove_aim(aim: usize, _: u32) -> usize {
        note("remove aim");
        aim
    }

    // Potions.
    pub extern "win64" fn has_keyword(potion: usize, _keyword: usize, _: usize) -> bool {
        /// Where a potion has its labels.
        const KEYWORDS: usize = 0x80;
        let potion = id(potion - KEYWORDS);
        scene(|scene| scene.yes("animated", 0.5, potion.0))
    }
    pub extern "win64" fn take_with_animation(_process: usize, person: usize, _: u32, potion: usize) -> bool {
        assert_eq!(who(person), ME);
        note(("animation", id(potion)));
        scene(|scene| scene.yes("plays", 0.5, ()))
    }
    pub extern "win64" fn take(person: usize, potion: usize, _: usize) -> bool {
        assert_eq!(who(person), ME);
        note(("drink", id(potion)));
        scene(|scene| scene.yes("drinks", 0.7, ()))
    }
    /// Gives the trees the place where the item stands.
    pub extern "win64" fn equipped_item(_context: usize) -> usize {
        places(|places| places.item)
    }
}

/// The functions that are replaced for as long as the process runs.
fn replace_functions(game: &mut Game) {
    macro_rules! replace {
        ($($address:literal => $function:ident),* $(,)?) => {
            // SAFETY: the signatures were compared with what the original's callers pass.
            unsafe { $(game.replace($address, answers::$function as *const c_void);)* }
        };
    }
    replace! {
        // `atexit`, which is for the end of the program.
        0x1_4293_6bcc => nothing, 0x1_4007_0090 => conditions, 0x1_40c6_ac00 => archetype_agrees, 0x1_40c7_3650 => purse,
        0x1_40c7_37e0 => is_paid_while_held, 0x1_4007_8da0 => cost, 0x1_4066_6140 => cost_for_both,
        0x1_40c6_62d0 => current_cost, 0x1_40d7_a100 => part, 0x1_4123_b7b0 => offense, 0x1_4123_b710 => defense,
        0x1_40df_7790 => is_crippled, 0x1_40c7_3b00 => can_be_woken, 0x1_40d8_fc20 => can_be_disarmed,
        0x1_40e0_0a20 => is_attacking, 0x1_40e0_0c10 => is_striking, 0x1_40e0_0c70 => is_shooting,
        0x1_40db_86a0 => is_blocking, 0x1_40e1_3750 => is_casting, 0x1_410b_1e70 => fights_hand_to_hand,
        0x1_40d9_66c0 => is_dark, 0x1_40e1_3a10 => casts_with_both, 0x1_40e0_0d90 => starts_action,
        0x1_40d8_9f00 => is_moved, 0x1_4108_d8d0 => is_engaged, 0x1_408a_1a30 => can_reach,
        0x1_40d7_9e90 => level, 0x1_40d8_66a0 => height, 0x1_40d8_9690 => handle, 0x1_4041_1410 => handle,
        0x1_410b_6a90 => distance_squared, 0x1_410b_6b10 => distance_squared_to, 0x1_410a_e940 => extents,
        0x1_40c6_6c50 => blast_reaches, 0x1_40da_b700 => faces, 0x1_40db_6ec0 => heading,
        0x1_410b_8b10 => is_in_arc, 0x1_410b_82a0 => range, 0x1_410b_8320 => melee_range,
        0x1_410b_8360 => weapon_range, 0x1_410b_83e0 => item_range, 0x1_410b_84e0 => wanted_range,
        0x1_410b_8420 => is_in_range, 0x1_410a_fde0 => flight_range, 0x1_40e0_0290 => attack,
        0x1_410b_04d0 => strikes_at, 0x1_40e7_ace0 => nothing, 0x1_40e7_ad00 => arms, 0x1_4103_f760 => score,
        0x1_4103_f730 => best_score, 0x1_410b_7eb0 => weapon_reach, 0x1_40e1_1730 => source_of_slot,
        0x1_40e0_10a0 => can_cast, 0x1_40c6_3050 => begin_cast, 0x1_40e1_38d0 => begin_cast_with_both,
        0x1_4040_2290 => cast_at_once, 0x1_40c6_6c10 => release, 0x1_40c6_3910 => interrupt,
        0x1_40c5_4020 => nothing, 0x1_40ff_96c0 => nothing, 0x1_40ff_98b0 => has_release_time,
        0x1_40c5_4070 => nothing, 0x1_40ff_9b40 => release_time, 0x1_4086_3280 => nothing,
        0x1_410a_f8c0 => projectile_speed, 0x1_40ff_2030 => is_aim_in_range, 0x1_40ff_2140 => can_aim_hit, 0x1_40ff_1da0 => update_aim,
        0x1_40ff_88f0 => remove_aim,
        0x1_40e3_52d0 => take_with_animation, 0x1_4088_d8b0 => equipped_item,
    }
}

/// Lets the scene say which labels potions have. Their own function for that is the same for all potions.
pub fn replace_keywords(game: &mut Game, potion: usize) {
    /// Where a potion has its labels, which have functions of their own, and that one among them.
    const KEYWORDS: usize = 0x80;
    const HAS: usize = 8;
    let function = virtual_function(potion + KEYWORDS, HAS);
    // SAFETY: the signature was compared with the call.
    unsafe { game.replace(function, answers::has_keyword as *const c_void) };
}

/// The actor values, effects and boards that the game's code for magic needs.
fn prepare(game: &mut Game) {
    /// Fills the table of what fights know of effects, and the constructor of what finds them.
    const FILL_TABLE: usize = 0x1_42ab_9530;
    const MAKE_FINDER: usize = 0x1_4105_4240;
    /// Angles that the original works out when it starts: 1 degree first, then 15, 90 and 120.
    const ANGLES: [usize; 4] = [0x1_42ab_9dc0, 0x1_42ab_9da0, 0x1_42ab_9de0, 0x1_42ab_9d80];
    /// What makes the keys of [`RESTRICTIONS`] when the original starts.
    const KEYS: [usize; 7] =
        [0x1_42ab_9f90, 0x1_42ab_a110, 0x1_42ab_a090, 0x1_42ab_9e10, 0x1_42ab_9f10, 0x1_42ab_9e90, 0x1_42ab_a010];
    static PREPARED: Once = Once::new();
    PREPARED.call_once(|| {
        replace_functions(game);
        let finder = Object::new(0x40);
        call!(FILL_TABLE, fn(),);
        for (init, (key, ours)) in KEYS.into_iter().zip(RESTRICTIONS) {
            call!(init, fn(),);
            // SAFETY: a key has its name behind its functions.
            assert_eq!(unsafe { game.text(key + 8) }, ours.name());
        }
        for angle in ANGLES {
            call!(angle, fn(),);
        }
        call!(MAKE_FINDER, fn(usize) -> usize, finder.address());
        std::mem::forget(finder);
    });
}

/// The ways to use magic with their timers, by the key of the game.
const RESTRICTIONS: [(usize, Key<Timer>); 7] = [
    (0x1_45ad_7af0, keys::MAGIC_RESTORE),
    (0x1_45ad_7b00, keys::MAGIC_SUMMON),
    (0x1_45ad_7b10, keys::MAGIC_STAGGER),
    (0x1_45ad_7b20, keys::MAGIC_DISARM),
    (0x1_45ad_7b30, keys::MAGIC_REANIMATE),
    (0x1_45ad_7b40, keys::MAGIC_PARALYZE),
    (0x1_45ad_7b50, keys::MAGIC_SCRIPT),
];

/// A timer as the game has it: when it began, and its length.
fn absolute(timer: Timer) -> [f32; 2] {
    timer.saved(Clock::default())
}

/// The timers of our board, in the same order as those of the game.
pub fn our_timers(board: &Board) -> Vec<[f32; 2]> {
    RESTRICTIONS.map(|(_, key)| absolute(board.value(key))).to_vec()
}

/// Some functions of items and casters, by their place.
pub mod slot {
    pub const CLASS: usize = 2;
    pub const SAVE: usize = 3;
    pub const LOAD: usize = 4;
    pub const CATEGORY: usize = 5;
    pub const CAN_BEGIN: usize = 6;
    pub const MUST_STOP: usize = 7;
    pub const CHANCE: usize = 8;
    pub const HOLD_TIME: usize = 9;
    pub const TARGET: usize = 10;
    pub const BEGIN: usize = 11;
    pub const STOP: usize = 12;
    pub const USE_AIM: usize = 13;
    pub mod item {
        pub const SHOULD_EQUIP: usize = 12;
        pub const PRICE: usize = 13;
        pub const LAY_DOWN: usize = 15;
        pub const CATEGORY: usize = 20;
        pub const MAKE_CASTER: usize = 21;
        pub const MAGIC: usize = 22;
    }
}

/// Makes an empty caster, as the game does before it reads one from a save.
pub fn empty_caster(caster: Caster) -> usize {
    /// `BSTDerivedCreator::Create` for each, in the order of their names.
    const CREATE: [usize; 16] = [
        0x1_4107_b640,
        0x1_4107_b6b0,
        0x1_4107_b720,
        0x1_4107_b790,
        0x1_4107_b800,
        0x1_4107_b870,
        0x1_4107_b8e0,
        0x1_4107_b950,
        0x1_4107_b9e0,
        0x1_4107_ba50,
        0x1_4107_bad0,
        0x1_4107_bb50,
        0x1_4107_bbc0,
        0x1_4107_bc30,
        0x1_4107_bca0,
        0x1_4107_bd10,
    ];
    call!(CREATE[caster as usize], fn(usize) -> usize, 0)
}

/// A virtual function of an object.
pub fn function(object: usize, slot: usize) -> usize {
    virtual_function(object, slot * 8)
}

/// Somebody of the game who uses magic.
pub struct Theirs {
    pub controller: Object,
    people: Vec<Actor>,
    casters: Vec<[Object; 4]>,
    state: Object,
    inventory: Object,
    board: Object,
    group: Object,
    lists: Object,
    /// What is only there for one moment.
    passing: Vec<Object>,
    /// The staff that has the magic of the case.
    pub staff: Object,
    /// The best thing to attack with.
    best: Object,
    best_list: Object,
    /// Whatever only has to stay.
    _functions: Vec<Box<[*const c_void; 0x140]>>,
}

impl Theirs {
    pub fn new(game: &mut Game) -> Self {
        prepare(game);
        let mut functions: Vec<Box<[*const c_void; 0x140]>> =
            (0..4).map(|_| Box::new([ptr::null::<c_void>(); 0x140])).collect();
        let [of_values, of_magic, of_casters, of_staff] = &mut functions[..] else { unreachable!() };
        of_values[1] = answers::value as *const c_void;
        of_values[3] = answers::base_value as *const c_void;
        of_magic[7] = answers::effects as *const c_void;
        of_magic[8] = answers::let_through as *const c_void;
        of_casters[0x78 / 8] = answers::nothing as *const c_void;
        of_casters[0xb0 / 8] = answers::source_of_caster as *const c_void;
        for place in [0x180, 0x198] {
            of_staff[place / 8] = answers::nothing as *const c_void;
        }
        let mut people: Vec<_> = (1..=PEOPLE as u32).map(|index| Actor::new(game, index)).collect();
        let mut casters: Vec<_> = (0..PEOPLE).map(|_| [(); 4].map(|()| Object::new(0x100))).collect();
        for (place, (person, casters)) in people.iter_mut().zip(&mut casters).enumerate() {
            const FLYING: usize = 0x5b0 / 8;
            const CASTER: usize = 0x3e0 / 8;
            const TAKE: usize = 0x8c8 / 8;
            person.functions[FLYING] = answers::projectile as *const c_void;
            person.functions[CASTER] = answers::caster as *const c_void;
            person.functions[TAKE] = answers::take as *const c_void;
            person.actor.set(0x58, functions[0].as_ptr());
            person.actor.set(0x110, functions[1].as_ptr());
            person.actor.set(0x1a, 0x41_u8);
            person.actor.set(0x14, number_of(place).0);
            for (source, caster) in casters.iter_mut().enumerate() {
                caster.set(0, functions[2].as_ptr());
                person.actor.set(0x3c8 + source * 8, caster.address());
            }
        }
        let mut staff = Object::new(0x300);
        staff.set(0, functions[3].as_ptr());
        staff.set(0x14, STAFF.0);
        staff.set(0x1a, 0x2b_u8);
        let board = Object::new(0x50);
        call!(0x1_4100_1430, fn(usize), board.address());
        let [mut controller, state, inventory, group, lists, best, best_list, mut attack] =
            [0x190, 0xc0, 0x1f8, 0x100, 0x80, 0x58, 0x10, 0x100].map(Object::new);
        attack.set(0, attack.address());
        controller.set(0x40, group.address());
        controller.set(0x48, state.address());
        controller.set(0x50, inventory.address());
        controller.set(0x58, board.address());
        places(|places| {
            *places = Places {
                people: people.iter().map(Actor::address).collect(),
                casters: casters.iter().map(|casters| casters.each_ref().map(Object::address)).collect(),
                effects: vec![0; PEOPLE],
                item: 0,
                attack: attack.address(),
                aim: 0,
            };
        });
        // SAFETY: a pointer in the image.
        unsafe { *game.global::<usize>(0x1_458c_ee98) = lists.address() };
        std::mem::forget(attack);
        Self {
            controller,
            people,
            casters,
            state,
            inventory,
            board,
            group,
            lists,
            passing: Vec::new(),
            staff,
            best,
            best_list,
            _functions: functions,
        }
    }

    /// Where somebody is.
    pub fn person(&self, place: Option<usize>) -> usize {
        place.map_or(0, |place| self.people[place].address())
    }

    fn keep(&mut self, size: usize) -> &mut Object {
        self.passing.push(Object::new(size.max(16)));
        self.passing.last_mut().unwrap()
    }

    /// A list of numbers or pointers in the memory of this moment.
    fn list<T: Copy>(&mut self, values: &[T], stride: usize) -> usize {
        let list = self.keep(values.len() * stride);
        for (place, &value) in values.iter().enumerate() {
            list.set(place * stride, value);
        }
        list.address()
    }

    /// Brings what the game finds in memory up to date with the scene. `magic` is that of the case.
    pub fn look_around(&mut self, game: &Game, magic: usize) {
        self.passing.clear();
        // Half of the fights have people by their handles.
        let (target, by_handle, is_fleeing, arms, player) =
            scene(|scene| (scene.target, scene.step % 2 == 0, scene.is_fleeing, scene.arms(), scene.player));
        set_player(game, self.people[player].address());
        let handle = |place: Option<usize>| place.map_or(0, |place| place as u32 + 1);
        self.controller.set(0x68, [handle(Some(ME)), handle(target)]);
        let cached = [self.person(Some(ME)), self.person(target)].map(|person| if by_handle { 0 } else { person });
        self.controller.set(0x178, cached);

        let [is_detected, is_known] = scene(|scene| ["detected", "known"].map(|what| scene.is(what, ME)));
        self.state.set(0x20, is_detected);
        self.state.set(0x22, is_known);
        self.state.set(0x6d, is_fleeing);
        let dangers: Vec<_> = scene(|scene| scene.dangers());
        let dangers: Vec<_> = dangers
            .into_iter()
            .map(|person| {
                let danger = self.keep(0x80);
                danger.set(0x14, person as u32 + 1);
                danger.address()
            })
            .collect();
        let list = self.list(&dangers, 8);
        self.state.set(0x80, list);
        self.state.set(0x90, dangers.len() as u32);

        let (nearest, farthest, best, _) = arms;
        self.inventory.set(0x1c4, nearest);
        self.inventory.set(0x1cc, farthest);
        self.best.set(8, 1000_u32);
        self.best.set(0x24, best << 4);
        self.best_list.set(0, self.best.address());
        self.inventory.set(8, self.best_list.address());
        self.inventory.set(0x18, u32::from(best != 0));

        let (opponents, neighbors, is_searching) =
            scene(|scene| (scene.opponents(), scene.neighbors(), scene.is("searching", ME)));
        let handles = |people: Vec<usize>| people.into_iter().map(|person| person as u32 + 1).collect::<Vec<_>>();
        let (opponents, neighbors) = (handles(opponents), handles(neighbors));
        let list = self.list(&opponents, 0xd0);
        self.group.set(8, list);
        self.group.set(0x18, opponents.len() as u32);
        self.group.set(0x98, u32::from(is_searching));
        let list = self.list(&neighbors, 4);
        self.lists.set(0x40, list);
        self.lists.set(0x50, neighbors.len() as u32);

        for place in 0..PEOPLE {
            self.update_person(place, magic);
        }
    }

    fn update_person(&mut self, place: usize, magic: usize) {
        let (at, life, blow, is_staggering, target, flags, is_under, stages) = scene(|scene| {
            let flag = |question, flag| if scene.yes(question, 0.1, place) { flag } else { 0 };
            (
                scene.place(place),
                scene.life(place),
                scene.blow(place),
                scene.is("staggers", place),
                scene.target_of(place),
                flag("disabled", 1_u32 << 11) | flag("deleted", 1 << 5),
                scene.is_under(place),
                scene.attack_stages(place),
            )
        });
        let weapon = self.keep(0x20);
        weapon.set(0x1a, 0x2b_u8);
        let weapon = weapon.address();
        let held: Vec<_> = stages
            .iter()
            .map(|&stage| {
                let data = self.keep(0x40);
                data.set(0x38, stage);
                data.address()
            })
            .collect();
        let items = self.keep(held.len() * 0x28);
        for (place, data) in held.iter().enumerate() {
            items.set(place * 0x28, weapon);
            items.set(place * 0x28 + 0x20, *data);
        }
        let items = items.address();
        let arms = self.keep(0x18);
        arms.set(0, items);
        arms.set(0x10, held.len() as u32);
        let arms = arms.address();
        // An effect of something else, and an empty place, are always there.
        let active = self.keep(0x50);
        active.set(0x48, if is_under { magic } else { 0x10 });
        let active = active.address();
        let other = self.keep(0x50).address();
        let list = self.list(&[other, 0, active], 8);
        let effects = self.keep(0x20);
        effects.set(0, list);
        effects.set(0x10, 3_u32);
        let effects = effects.address();
        places(|places| places.effects[place] = effects);

        let person = &mut self.people[place];
        person.process.set(0, arms);
        person.place(at);
        person.actor.set(0x10, flags);
        person.actor.set(0x130, life << 17 | blow << 25);
        person.actor.set(0x134, if is_staggering { 1_u32 << 9 } else { 0 });
        person.actor.set(0x380, target.map_or(0, |target| target as u32 + 1));
        for source in 0..4 {
            let (spell, progress, held_for) = scene(|scene| {
                let (spell, progress) = scene.casts(place, source);
                (spell.map_or(0, |spell| scene.book.address(spell)), progress, scene.held_seconds(source))
            });
            let caster = &mut self.casters[place][source];
            caster.set(0x28, spell);
            caster.set(PROGRESS, progress as u32);
            caster.set(0x34, held_for);
        }
    }

    /// Chooses the spell for the right hand of the fighter.
    pub fn choose_right(&mut self, magic: usize) {
        self.people[ME].actor.set(0x3f0, magic);
    }

    /// Gives the game the timers of a board, and takes them back.
    pub fn set_timers(&mut self, board: &Board) {
        for (key, ours) in RESTRICTIONS {
            let timer = absolute(board.value(ours));
            call!(0x1_409b_b070, fn(usize, usize, &[f32; 2]), self.board.address(), key, &timer);
        }
    }

    /// The same timers as the game has them now.
    pub fn timers(&self) -> Vec<[f32; 2]> {
        let timer = |(key, _): (usize, Key<Timer>)| {
            let mut timer = [0.0_f32; 2];
            let board = self.board.address();
            call!(0x1_409b_af30, fn(usize, &mut [f32; 2], usize) -> usize, board, &mut timer, key);
            timer
        };
        RESTRICTIONS.map(timer).to_vec()
    }

    /// An item with magic in it: its own class for the vessel and the way to use it.
    pub fn item(&self, vessel: Vessel, caster: Caster, form: usize, score: f32) -> usize {
        const FIRST: usize = 0x1_4105_ab70;
        const SIZE: usize = 0x1b0;
        let create = FIRST + caster as usize * SIZE;
        let item = call!(create, fn(u32, usize, f32) -> usize, vessel.kind() as u32, form, score);
        // So many others hold on to it that the game never deletes it.
        write(item, 8, 1000_u32);
        item
    }

    /// Lets the trees find an item.
    pub fn hold(&mut self, item: usize) {
        let place = self.keep(8);
        place.set(0, item);
        let place = place.address();
        places(|places| places.item = place);
    }
}

/// What an aim is for, by what the use of magic decides: the person, the flags, the purpose, how badly they aim, the
/// range and the time until the shot.
pub type SeenAim = (Option<usize>, u32, u32, [u32; 3]);

/// The same of the game's aim.
pub fn aim_of(aim: usize) -> SeenAim {
    let target: u32 = read(aim, 0x24);
    let numbers = [0xb4, 0xb0, 0xa8].map(|place| read::<u32>(aim, place));
    let slot = read::<u32>(aim, 0x30) & 0xff;
    (target.checked_sub(1).map(|target| target as usize), read(aim, 0x34), slot, numbers)
}

/// Whether the casters of the game and ours have the same numbers.
const _: () = assert!(Progress::Hitting as u32 == 6);
