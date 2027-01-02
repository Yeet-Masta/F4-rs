//! Functions that stand in for those of the game that commands call. They note what was wanted as a deed, or answer as
//! the made-up world says.

use std::{cell::Cell, ffi::c_void, process, ptr, sync::OnceLock};

use f4_ai::values::Layer;
use f4_forms::FormId;
use f4_gameplay::{
    commands::people::{
        Deed,
        deeds::{Controls, Hanging, Impact, Notice, Remembered, WeaponUse},
    },
    factions::{Attitude, relationships::Level},
};
use f4_oracle::game::{self, Game};
use f4_world::ownership::Who;

use super::{
    memory::{
        self, ACTOR_FLAGS, CASTER_SIZE, CASTERS, COUNTED, EXTRA_CASTER, MAGIC_TARGET, STATES, address, number, part,
        read, whole, write,
    },
    notes::{self, actor, link, note, some, thing, works},
};
use crate::facts::{self, kind};

/// Keys for facts that are in no field.
pub mod key {
    pub const IS_DEAD: usize = 0x600;
    pub const IS_CHILD: usize = 0x3f0;
    pub const IS_INVULNERABLE: usize = 0x602;
    pub const BURSTS: usize = 0x603;
    pub const IS_KNOCKED_DOWN: usize = 0x604;
    pub const CAN_MOVE: usize = 0x605;
    pub const IS_FAR: usize = 0x606;
    pub const CELL_IS_LOADED: usize = 0x607;
    pub const HAS_MODEL: usize = 0x608;
    pub const HAS_PHYSICS: usize = 0x609;
    pub const IS_ASLEEP: usize = 0x60a;
    pub const FIGHTS: usize = 0x60b;
    pub const IS_HOSTILE: usize = 0x60c;
    pub const IS_COMBATANT: usize = 0x60d;
    pub const IS_TALKING: usize = 0x60e;
    pub const PACKAGE_SPELL: usize = 0x60f;
    pub const CASTS: usize = 0x610;
    pub const IS_TARGET: usize = 0x611;
    pub const MEMBER: usize = 0x612;
    pub const CRIME_FACTION: usize = 0x613;
    pub const BOUNTY: usize = 0x614;
    pub const IS_ARRESTED: usize = 0x615;
    pub const RELATIONSHIP: usize = 0x616;
    pub const WEARS: usize = 0x617;
    pub const HAS_WORTH: usize = 0x618;
    pub const CAN_HOLD: usize = 0x619;
    pub const MAGIC_KIND: usize = 0x61a;
    pub const PERK_RANK: usize = 0x61b;
    pub const HAS_PACKAGE: usize = 0x61c;
    pub const TARGET: usize = 0x61d;
    pub const IS_FOLLOWER: usize = 0x61e;
    pub const FOLLOWERS: usize = 0x61f;
    pub const IS_MOUNTED: usize = 0x620;
    pub const IDLE: usize = 0x621;
    pub const HAS_BEHAVIOR: usize = 0x622;
    pub const IS_DRIVEN: usize = 0x623;
    pub const VALUE: usize = 0x624;
    pub const LEVEL: usize = 0x625;
    pub const BASE_LEVEL: usize = 0x626;
    pub const STRENGTHS: usize = 0x627;
}

/// The actor values that the game asks for by itself.
pub const HEALTH: u32 = facts::numbered(kind::ACTOR_VALUE, 0);
pub const IGNORES_CRIPPLED: u32 = facts::numbered(kind::ACTOR_VALUE, 1);
pub const INVISIBILITY: u32 = facts::numbered(kind::ACTOR_VALUE, 2);

/// A value of something now. It can change with every deed.
pub fn value(of: u32, value: u32) -> f32 {
    let real = facts::real(key::VALUE, of ^ notes::done() << 16, value);
    // Some are small, and some are less than 0.
    if value == INVISIBILITY { real / 64.0 } else { real }
}

pub fn level(of: u32) -> u16 {
    1 + facts::below(key::LEVEL, of, notes::done(), 5) as u16
}

pub fn strengths() -> [f32; 2] {
    [0, 1].map(|which| facts::real(key::STRENGTHS, which, 0))
}

pub fn has_model(number: u32) -> bool {
    facts::below(key::HAS_MODEL, number, 0, 4) != 0
}

pub fn is_cell_loaded(number: u32) -> bool {
    facts::below(key::CELL_IS_LOADED, number, 0, 4) != 0
}

pub fn wears(by: u32, what: u32) -> bool {
    memory::carried(by, what) > 0 && facts::whether(key::WEARS, by, what)
}

/// A number for a text.
pub fn hash(text: &str) -> u32 {
    text.bytes().fold(0, |hash, letter| hash * 31 + u32::from(letter))
}

/// The idle that has a name, or 0.
pub fn idle(name: &str) -> u32 {
    facts::form(key::IDLE, hash(name), 0, kind::IDLE)
}

/// Who owns something: a single actor, or everybody with this base.
fn owner(place: usize) -> Who {
    let owner = number(place);
    if facts::is_actor(owner) { Who::Actor(FormId(owner)) } else { Who::Base(link(owner)) }
}

fn attitude(number: u32) -> Attitude {
    Attitude::from_number(number as i32)
}

fn form(place: usize) -> FormId {
    FormId(number(place))
}

/// # Safety
///
/// There must be a text that ends with 0.
unsafe fn text(place: usize) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { game::text(ptr::with_exposed_provenance(place)) }
}

/// # Safety
///
/// There must be one of the game's interned texts, which here only have the place of the text.
unsafe fn interned(place: usize) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { text(read(place, 0)) }
}

fn name_of(place: usize) -> *const c_void {
    memory::text(notes::name(number(place)))
}

thread_local! {
    /// What is taken from a leveled list, and how often.
    static FROM_LIST: Cell<Option<(u32, i32)>> = const { Cell::new(None) };
}

type StandIn = (usize, *const c_void);

/// Functions by where the game has them, or where a table has them. What stands behind `=>` is what they do.
macro_rules! stand_ins {
    ($($place:literal ($($name:tt: $kind:ty),*) $(-> $answer:ty)? => $does:expr;)*) => {
        [$({
            unsafe extern "win64" fn stand_in($($name: $kind),*) $(-> $answer)? { $does }
            ($place, stand_in as *const c_void)
        }),*]
    };
}

/// The tables of functions that objects have.
pub struct Tables {
    pub form: usize,
    pub counted: usize,
    pub animated: usize,
    pub values: usize,
    pub target: usize,
    pub state: usize,
    pub caster: usize,
    pub name: usize,
    pub list: usize,
}

/// A table with these functions at these places, in which all others end the process.
fn table(stand_ins: &[StandIn]) -> usize {
    const ENTRIES: usize = 0x900 / 8;
    unsafe extern "win64" fn unexpected(about: usize) {
        eprintln!("a method that nobody expects, of {:#x} at {:#x}", number(about), part(about));
        process::abort();
    }
    let mut table = vec![(unexpected as *const c_void).expose_provenance(); ENTRIES];
    for (place, function) in stand_ins {
        table[place / 8] = function.expose_provenance();
    }
    table.leak().as_ptr().expose_provenance()
}

pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        form: table(&methods()),
        counted: table(&stand_ins! { 0x8 (_: usize) => (); }),
        animated: table(&animated()),
        values: table(&values()),
        target: table(&stand_ins! {
            0x20 (target: usize) -> bool => facts::whether(key::IS_INVULNERABLE, number(target), 0);
        }),
        state: table(&stand_ins! { 0x120 (state: usize) -> u32 => memory::life(number(state)); }),
        caster: table(&stand_ins! {
            0x10 (caster: usize, spell: usize, _: usize, at: usize) => note(Deed::Cast {
                by: thing(number(caster)),
                spell: form(spell),
                source: source(caster),
                at: some(number(at), thing),
            });
        }),
        name: table(&stand_ins! { 0x40 (what: usize) -> *const c_void => name_of(what); }),
        list: table(&stand_ins! {
            0x58 (list: usize, kind: u8) -> bool => can_hold(number(list), kind);
        }),
    })
}

pub fn can_hold(list: u32, kind: u8) -> bool {
    facts::whether(key::CAN_HOLD, list, kind.into())
}

/// With which hand, or without one, a part of something casts.
fn source(caster: usize) -> u32 {
    ((part(caster) - CASTERS) / CASTER_SIZE) as u32
}

pub fn can_cast(by: u32, source: u32) -> bool {
    facts::below(key::CASTS, by, source, 4) != 0
}

/// The layout of what the game wants to be taken out of something.
///
/// # Safety
///
/// It has to be one.
unsafe fn note_removal(from: usize, removal: usize) {
    const DROPPED: u32 = 3;
    // SAFETY: the caller vouches for it.
    let (what, count, reason): (usize, i32, u32) =
        unsafe { (read(removal, 0x20), read(removal, 0x28), read(removal, 0x2c)) };
    let from = thing(number(from));
    note(if reason == DROPPED {
        Deed::Drop { who: from, what: some(number(what), FormId), count }
    } else {
        assert_eq!(reason, 0);
        Deed::RemoveItems { from, what: form(what), count }
    });
}

/// The methods of references and forms.
fn methods() -> Vec<StandIn> {
    let of_forms = stand_ins! {
        0x68 (what: usize, change: u32) => note_change(what, change);
        0x170 (_: usize) -> bool => true;
        0x1d0 (what: usize) -> *const c_void => name_of(what);
        0x338 (spell: usize) -> u32 => magic_kind(number(spell));
    };
    let of_things = stand_ins! {
        // SAFETY: the game passes room for a handle, and what is taken.
        0x368 (from: usize, handle: usize, removal: usize) -> usize => unsafe {
            note_removal(from, removal);
            write(handle, 0, 0_u32);
            handle
        };
        0x390 (who: usize, what: usize, is_fixed: bool) => note(Deed::SetFixed {
            who: actor(number(who)),
            what: form(what),
            is_fixed,
        });
        0x3a0 (who: usize, slot: u32, _: bool) => note(Deed::UnequipSlot { who: thing(number(who)), slot });
        0x3a8 (who: usize) => note(Deed::TakeAllOff(actor(number(who))));
        0x3e0 (by: usize, source: u32) -> usize => {
            if can_cast(number(by), source) { whole(by) + CASTERS + source as usize * CASTER_SIZE } else { 0 }
        };
        0x3e8 (who: usize) -> usize => who + MAGIC_TARGET;
        0x3f0 (who: usize) -> bool => facts::whether(key::IS_CHILD, number(who), 0);
        0x460 (what: usize) -> usize => if has_model(number(what)) { what } else { 0 };
        0x588 (what: usize, _: bool) => note(Deed::ResetItems(thing(number(what))));
    };
    let of_actors = stand_ins! {
        0x600 (who: usize, _: bool) -> bool => is_dead(number(who));
        0x660 (who: usize, _: bool, is_seen: bool) => note(Deed::Resurrect { who: actor(number(who)), is_seen });
        0x740 (who: usize, is_on: bool, strength: f32) => note(Deed::Bend {
            who: actor(number(who)),
            strength: is_on.then_some(strength),
        });
        0x7a8 (who: usize, with: usize, at: usize, with_at: usize) => {
            // SAFETY: places are kept as in the stand-in that sets them.
            let place = |place: usize| if place == 0 { 0 } else { number(unsafe { read(place, 0) }) };
            note(Deed::Talk {
                who: actor(number(who)),
                with: actor(number(with)),
                at: [at, with_at].map(|at| some(place(at), thing)),
            });
        };
        0x7c0 (who: usize, _: usize, _: bool, _: bool, _: bool, cell: usize, to: usize) => note(Deed::Flee {
            who: actor(number(who)),
            to_cell: some(number(cell), link),
            to: some(number(to), thing),
        });
        0x7d8 (who: usize) => note(Deed::UpdateVisible(actor(number(who))));
        0x7e0 (who: usize, part: f32) => {
            assert_eq!(part.to_bits(), 1.0_f32.to_bits());
            note(Deed::ShowWhole(actor(number(who))));
        };
        0x7f0 (who: usize) -> bool => memory::fights(number(who));
        0x800 (who: usize) => note(Deed::StopFight(actor(number(who))));
        0x828 (who: usize, state: u32) => {
            assert_eq!(state, 0);
            note(Deed::EndBleedout(actor(number(who))));
        };
        0x880 (who: usize, _: usize, _: f32) => note(Deed::DieWithoutHealth(actor(number(who))));
    };
    let of_player = stand_ins! {
        0x6b0 (_: usize, faction: usize, is_violent: bool, caps: u32) => {
            assert!(!is_violent);
            note(Deed::SetBounty { faction: link(number(faction)), caps });
        };
        0x6b8 (_: usize, faction: usize, is_violent: bool, caps: i32) => note(Deed::ChangeBounty {
            faction: link(number(faction)),
            is_violent,
            caps,
        });
        0x6c8 (_: usize, faction: usize) -> u32 => facts::below(key::BOUNTY, number(faction), notes::done(), 1000);
        0x6d0 (_: usize, faction: usize, loses_stolen_things: bool, is_shown: bool) => note(Deed::GoToJail {
            faction: some(number(faction), link),
            loses_stolen_things,
            is_shown,
        });
        0x840 (_: usize, skill: usize, by: f32) => note(Deed::UseSkill { skill: link(number(skill)), by });
    };
    [&of_forms[..], &of_things, &of_actors, &of_player].concat()
}

/// Most changes follow from something else that is noted. Only the delay of a quest is written without a function.
fn note_change(what: usize, change: u32) {
    const DELAY: u32 = 4;
    if facts::kind_of(number(what)) == kind::QUEST && change == DELAY {
        // SAFETY: a quest has this field.
        let seconds = unsafe { read(what, memory::QUEST_DELAY) };
        note(Deed::SetQuestDelay { quest: link(number(what)), seconds });
    }
}

pub fn is_dead(number: u32) -> bool {
    facts::below(key::IS_DEAD, number, 0, 5) == 0
}

/// What sort of magic a spell is.
pub fn magic_kind(spell: u32) -> u32 {
    facts::below(key::MAGIC_KIND, spell, 0, 12)
}

pub fn has_behavior(number: u32) -> bool {
    facts::below(key::HAS_BEHAVIOR, number, 0, 4) != 0
}

/// The methods of a reference for its behavior. What stands for the behavior is the reference itself.
fn animated() -> [StandIn; 2] {
    stand_ins! {
        0x8 (what: usize, event: usize) -> bool => {
            // SAFETY: the game passes an interned text.
            note(Deed::SendAnimation { to: thing(number(what)), event: unsafe { interned(event) } });
            works()
        };
        0x20 (what: usize, found: usize) -> bool => {
            let has_one = has_behavior(number(what));
            if has_one {
                let counted = whole(what) + COUNTED;
                // SAFETY: the game passes room for a pointer, and counts who has it.
                unsafe {
                    write(counted, 8, read::<u32>(counted, 8) + 1);
                    write(found, 0, counted);
                }
            }
            has_one
        };
    }
}

fn layer(number: u32) -> Layer {
    [Layer::Permanent, Layer::Temporary, Layer::Damage][number as usize]
}

fn values() -> [StandIn; 4] {
    stand_ins! {
        0x8 (of: usize, which: usize) -> f32 => value(number(of), number(which));
        0x30 (of: usize, layer: u32, value: usize, by: f32) => note(Deed::ChangeValue {
            of: thing(number(of)),
            layer: self::layer(layer),
            value: link(number(value)),
            by,
        });
        0x40 (of: usize, value: usize, by: f32) => note(Deed::RestoreValue {
            of: thing(number(of)),
            value: link(number(value)),
            by,
        });
        0x48 (of: usize, value: usize, to: f32) => note(Deed::SetValue {
            of: thing(number(of)),
            value: link(number(value)),
            to,
        });
    }
}

/// Lets the game call the functions here instead of its own.
pub fn replace(game: &mut Game) {
    let lists = [
        basics().to_vec(),
        about_values().to_vec(),
        about_life().to_vec(),
        about_fights().to_vec(),
        about_factions().to_vec(),
        about_things().to_vec(),
        about_magic().to_vec(),
        about_looks().to_vec(),
        about_behavior().to_vec(),
        about_quests().to_vec(),
        about_player().to_vec(),
    ];
    for (place, function) in lists.concat() {
        // SAFETY: the functions here have the signatures of those that they stand in for, as far as they look at what
        // they get.
        unsafe { game.replace(place, function) };
    }
}

/// Writes a line as the game would, whose format has words for these.
///
/// # Safety
///
/// The format has to fit to what is given.
unsafe fn format(format: usize, given: [usize; 4]) -> String {
    // SAFETY: the game passes a text.
    let format = unsafe { text(format) };
    let mut given = given.into_iter();
    let mut line = String::new();
    let mut rest = format.as_str();
    while let Some(at) = rest.find('%') {
        line.push_str(&rest[..at]);
        let end = at + rest[at..].find(|letter: char| letter.is_ascii_alphabetic()).unwrap();
        let next = given.next().unwrap();
        line.push_str(&match (&rest[at + 1..end], &rest[end..=end]) {
            // SAFETY: the format says that it is a text.
            ("", "s") => unsafe { text(next) },
            ("", "u") => (next as u32).to_string(),
            ("", "d" | "i") => (next as i32).to_string(),
            (".2" | ".02", "f") => format!("{:.2}", f64::from_bits(next as u64)),
            ("", "f") => format!("{:.6}", f64::from_bits(next as u64)),
            other => panic!("{other:?} in {format}"),
        });
        rest = &rest[end + 1..];
    }
    line + rest
}

fn basics() -> [StandIn; 18] {
    const ACTOR: usize = 0x1_436c_c750;
    const PERSON: usize = 0x1_436d_54e0;
    const SPELL: usize = 0x1_436c_ec50;
    const WORTH: usize = 0x1_436c_feb0;
    const CASTER: usize = 0x1_436d_2700;
    const IDLE: usize = 0x1_436c_bc98;

    stand_ins! {
        0x1_4293_6c62 (from: usize, _: usize, _: usize, to: usize) -> usize => {
            let number = number(from);
            let fits = match to {
                ACTOR => facts::kind_of(number) == kind::ACTOR,
                PERSON => facts::kind_of(number) == kind::PERSON,
                SPELL => facts::kind_of(number) == kind::SPELL,
                IDLE => facts::kind_of(number) == kind::IDLE,
                WORTH => has_worth(number),
                CASTER => true,
                other => panic!("nobody expects a cast to {other:#x}"),
            };
            if from != 0 && fits { from } else { 0 }
        };
        0x1_4126_2e90 (_: usize, line: usize, a: usize, b: usize, c: usize, d: usize) => {
            // SAFETY: the game passes a format and what fits to it.
            notes::print(unsafe { format(line, [a, b, c, d]) });
        };
        0x1_4040_bc60 (what: usize) -> *const c_void => memory::text(notes::name(memory::base(number(what))));
        0x1_4015_99b0 (what: usize) -> *const c_void => name_of(what);
        // SAFETY: the game passes a handle and room for a pointer, and counts who has it.
        0x1_4002_3870 (handle: usize, found: usize) => unsafe { find(handle, found) };
        // SAFETY: as above.
        0x1_4000_ac90 (handle: usize, found: usize) => unsafe { find(handle, found) };
        // SAFETY: the game passes room for a handle.
        0x1_4041_1410 (what: usize, handle: usize) -> usize => unsafe { write_handle(handle, what) };
        // SAFETY: as above.
        0x1_4000_aac0 (handle: usize, what: usize) -> usize => unsafe { write_handle(handle, what) };
        // SAFETY: the game passes room for an interned text.
        0x1_41b4_1d40 (to: usize, text: usize) -> usize => unsafe {
            write(to, 0, text);
            to
        };
        0x1_41b4_1ca0 (to: usize) -> usize => to;
        0x1_41b4_1e60 (_: usize) => ();
        0x1_41b1_0930 (_: usize) => ();
        0x1_41b1_0bf0 (_: usize) => ();
        0x1_41b1_0fc0 (_: usize) => ();
        0x1_41b1_1be0 (_: usize) => ();
        0x1_402f_7b50 (to: usize, what: usize, _: usize) -> usize => unsafe {
            // SAFETY: the game passes room for what a thing is and for its parts.
            write(to, 0, what);
            write(to, 8, 0_usize);
            to
        };
        0x1_400f_73a0 (_: usize, cell: usize, _: bool) -> bool => is_cell_loaded(number(cell));
        0x1_40d7_02a0 (who: usize) -> usize => address(memory::base(number(who)));
    }
}

pub fn has_worth(number: u32) -> bool {
    facts::below(key::HAS_WORTH, number, 0, 4) != 0
}

/// # Safety
///
/// The first has to be the place of a handle, and the second of a pointer.
unsafe fn find(handle: usize, found: usize) {
    // SAFETY: the caller vouches for it. Everything in the world has a count.
    unsafe {
        let what = address(read(handle, 0));
        if what != 0 {
            write(what, COUNTED + 8, read::<u32>(what, COUNTED + 8) + 1);
        }
        write(found, 0, what);
    }
}

/// # Safety
///
/// There has to be room for a handle.
unsafe fn write_handle(handle: usize, what: usize) -> usize {
    // SAFETY: the caller vouches for it.
    unsafe { write(handle, 0, number(what)) };
    handle
}

/// Notes a bit of a base that changes.
fn note_flag(base: usize, flag: u32, is_set: bool) {
    const ESSENTIAL: u32 = 1 << 1;
    const FOLLOWS_LEVEL: u32 = 1 << 7;
    const PROTECTED: u32 = 1 << 11;
    let person = link(number(base));
    note(match flag {
        ESSENTIAL => Deed::SetEssential { person, is_essential: is_set },
        FOLLOWS_LEVEL if is_set => Deed::FollowPlayersLevel(person),
        PROTECTED => Deed::SetProtected { person, is_protected: is_set },
        other => panic!("nobody expects the flag {other:#x}"),
    });
}

fn about_values() -> [StandIn; 17] {
    stand_ins! {
        0x1_4006_b1f0 () -> usize => {
            let values = address(0xc2_01);
            // SAFETY: the object has room.
            unsafe {
                write(values, 0xd8, address(HEALTH));
                write(values, 0xf8, address(IGNORES_CRIPPLED));
                write(values, 0x108, address(INVISIBILITY));
            }
            values
        };
        0x1_4014_9720 (base: usize, flag: u32, is_set: bool, _: bool) => note_flag(base, flag, is_set);
        0x1_4014_9870 (base: usize, level: u16) => note(Deed::SetLevel { person: link(number(base)), level });
        0x1_4014_9890 (base: usize, level: u16) => note(Deed::SetLeastLevel { person: link(number(base)), level });
        0x1_4014_98b0 (base: usize, level: u16) => note(Deed::SetHighestLevel { person: link(number(base)), level });
        0x1_4014_97f0 (base: usize) -> u16 => base_level(number(base));
        0x1_405b_4f30 (base: usize, class: usize) => note(Deed::SetClass {
            person: link(number(base)),
            class: some(number(class), link),
        });
        0x1_40db_67f0 (who: usize) => note(Deed::ForgetValues(actor(number(who))));
        0x1_40d7_9e90 (who: usize) -> u16 => level(number(who));
        0x1_40ea_1b30 (_: usize, level: u16) => note(Deed::SetPlayersLevel(level));
        0x1_40ea_1ca0 (_: usize) => note(Deed::UpdatePlayersLevel);
        0x1_40ea_1d60 (_: usize, level: u32) => note(Deed::RaisePlayerTo(level));
        0x1_40ea_18a0 (_: usize, skill: usize) => note(Deed::RaiseSkill(some(number(skill), link)));
        0x1_401a_c290 (_: usize) => ();
        0x1_403f_d150 (who: usize) => note(Deed::TakeFromListsAnew(actor(number(who))));
        0x1_403f_e5f0 (who: usize, _: bool, _: bool) => note(Deed::WearDefaults(actor(number(who))));
        0x1_4006_b2a0 () -> usize => address(0xc3_01);
    }
}

pub fn base_level(person: u32) -> u16 {
    facts::bits(key::BASE_LEVEL, person, 0) as u16
}

/// Where the body of somebody has parts: the torso first, whose condition is a value.
const TORSO: usize = 0x1c00;

/// The body of somebody. It has a limb for each actor value that can be a condition.
fn body(who: usize) -> usize {
    const LIMBS: usize = 0x58;
    const CAN_BE_CRIPPLED: u8 = 1 << 5;
    for (place, condition) in facts::forms(kind::ACTOR_VALUE).enumerate() {
        let limb = address(0xc601 + place as u32);
        // SAFETY: both have room.
        unsafe {
            write(limb, 0x100, address(condition));
            write(limb, 0x114, CAN_BE_CRIPPLED);
            write(who, TORSO + LIMBS + place * 8, limb);
        }
    }
    who + TORSO
}

/// The condition of the torso of somebody, if it bursts when they die.
pub fn bursts(number: u32) -> Option<u32> {
    facts::whether(key::BURSTS, number, 0)
        .then(|| facts::numbered(kind::ACTOR_VALUE, facts::below(key::BURSTS, number, 1, 3)))
}

fn about_life() -> [StandIn; 18] {
    stand_ins! {
        0x1_40d7_8330 (who: usize, killer: usize, _: f32, _: bool, _: bool) => note(Deed::Kill {
            who: actor(number(who)),
            killer: some(number(killer), actor),
        });
        0x1_40d6_fdc0 (who: usize) -> usize => body(whole(who));
        0x1_4055_f600 (body: usize, _: u32) -> usize => {
            const CONDITION: usize = 0x100;
            const FLAGS: usize = 0x114;
            /// The part can explode, and does when somebody dies.
            const BURSTS: u8 = 1 << 3 | 1 << 6;
            let condition = bursts(number(body));
            // SAFETY: there is room behind the torso.
            unsafe {
                write(body, CONDITION + 0x40, address(condition.unwrap_or_default()));
                write(body, FLAGS + 0x40, if condition.is_some() { BURSTS } else { 1 << 3 });
            }
            body + 0x40
        };
        0x1_40e0_3ea0 (_: usize) -> bool => false;
        0x1_40fb_de20 (hit: usize) -> usize => hit;
        0x1_40fb_def0 (_: usize) => ();
        0x1_40d9_da90 (who: usize) => note(Deed::BlowUp(actor(number(who))));
        0x1_4040_5e50 (what: usize) -> usize => if has_model(number(what)) { what } else { 0 };
        0x1_40d9_1080 (who: usize, _: usize) -> bool => facts::whether(key::IS_HOSTILE, number(who), 0);
        0x1_40d7_4000 (who: usize, is_ghost: bool) => note(Deed::SetGhost { who: actor(number(who)), is_ghost });
        0x1_40df_cab0 (who: usize, stays_down: bool) => note(Deed::SetStaysDown { who: actor(number(who)), stays_down });
        0x1_40d9_8d90 (who: usize, stage: u32) => note(Deed::SetCriticalStage { who: actor(number(who)), stage });
        0x1_40d5_be80 (_: usize, _: usize) => ();
        0x1_40e4_6050 (process: usize, _: usize) => note(Deed::EndIdle(actor(number(process))));
        0x1_40d8_9f50 (who: usize, is_unconscious: bool) => note(Deed::SetUnconscious {
            who: actor(number(who)),
            is_unconscious,
        });
        0x1_40da_eec0 (who: usize) => note(Deed::ForgetWay(actor(number(who))));
        0x1_40e3_b410 (process: usize, _: f32) => note(Deed::ForgetIdleTime(actor(number(process))));
        0x1_404e_4420 (who: usize, _: bool) => note(Deed::Disable(actor(number(who))));
    }
}

fn about_fights() -> [StandIn; 30] {
    stand_ins! {
        0x1_40da_8e80 (who: usize) -> bool => facts::whether(key::IS_TALKING, number(who), 0);
        0x1_40e9_9520 (_: usize) -> bool => facts::whether(key::IS_ASLEEP, 0, 0);
        0x1_40e9_96d0 (_: usize) => note(Deed::WakePlayer);
        0x1_40f0_9940 (_: usize, who: usize) => note(Deed::ForgetBriefChange(actor(number(who))));
        0x1_40e2_a4f0 (process: usize, begins: bool) => {
            assert!(begins);
            note(Deed::BeginsFight(actor(number(process))));
        };
        0x1_40df_e140 (who: usize) -> bool => facts::whether(key::IS_COMBATANT, number(who), 0);
        0x1_4089_df50 (controller: usize, target: usize) -> bool =>
            facts::whether(key::FIGHTS, number(controller), number(target));
        0x1_40e3_b430 (_: usize, who: usize, against: usize, _: usize) => note(Deed::Fight {
            who: actor(number(who)),
            against: actor(number(against)),
        });
        0x1_408a_0000 (_: usize, _: bool) => ();
        // SAFETY: the game passes room for what it has just asked for.
        0x1_410a_3db0 (selector: usize, _: usize, opponent: usize, _: u32) -> usize => unsafe {
            write(selector, 0, opponent);
            selector
        };
        0x1_4089_ea20 (controller: usize, selector: usize) => note(Deed::PreferOpponent {
            who: actor(number(controller)),
            // SAFETY: the stand-in above has written it.
            opponent: actor(number(unsafe { read(selector, 0) })),
        });
        0x1_40e6_fb20 (process: usize) -> usize => {
            if facts::whether(key::PACKAGE_SPELL, number(process), 0) { address(facts::numbered(kind::SPELL, 0)) } else { 0 }
        };
        0x1_40c6_3050 (caster: usize, _: usize, _: usize, _: bool) => {
            note(Deed::CastSpellOfPackage(actor(number(caster))));
        };
        0x1_4009_4a60 (extra: usize, _: usize) => {
            // SAFETY: the object has this field.
            if unsafe { read(whole(extra), memory::ENDS_SOON) } {
                note(Deed::EndFightSoon(actor(number(extra))));
            }
            note(Deed::ForgetCrimesOfPlayer(actor(number(extra))));
        };
        0x1_40d8_7870 (who: usize, is_angry: bool) => note(Deed::SetAngry { who: actor(number(who)), is_angry });
        0x1_40f0_94e0 (_: usize, who: usize, also_of_teammates: bool) => note(Deed::StopFightsAndAlarms {
            about: actor(number(who)),
            also_of_teammates,
        });
        0x1_40d7_3df0 (who: usize, is_alert: bool) => note(Deed::SetAlert { who: actor(number(who)), is_alert });
        0x1_40df_cbb0 (who: usize, style: usize) => note(Deed::SetCombatStyle {
            who: actor(number(who)),
            style: some(number(style), link),
        });
        0x1_40db_7d90 (who: usize, _: bool) => note(Deed::DressAnew(actor(number(who))));
        0x1_40d8_0050 (
            who: usize, weapon: usize, at: usize, target: usize, attacks: i32, target_at: usize, crouches_to_reload: bool,
            holds_fire: bool, always_hits: bool, does_no_damage: bool
        ) => note(Deed::UseWeapon(WeaponUse {
            who: actor(number(who)),
            weapon: some(number(weapon), FormId),
            at: some(number(at), thing),
            target: some(number(target), thing),
            target_at: some(number(target_at), thing),
            attacks,
            crouches_to_reload,
            holds_fire,
            always_hits,
            does_no_damage,
        }));
        0x1_40df_fdd0 (_: usize, index: usize) -> usize => index;
        0x1_40d5_85d0 (_: usize, weapon: usize, from: usize, _: usize, ammo: usize) => note(Deed::FireWeapon {
            from: thing(number(from)),
            weapon: form(weapon),
            ammo: some(number(ammo), FormId),
        });
        0x1_40db_8920 (who: usize) -> u32 => facts::below(key::IS_FAR, number(who), 0, 2);
        0x1_40e7_3f40 (_: usize, who: usize, from: usize, force: f32) => note(Deed::Push {
            who: actor(number(who)),
            from: thing(number(from)),
            force,
        });
        0x1_40d1_ae30 (_: usize, what: usize, force: f32, radius: f32) => note(Deed::PushAllAround {
            what: thing(number(what)),
            force,
            radius,
        });
        0x1_4013_a360 (base: usize) -> usize => {
            const DATA: usize = 0x1e00;
            // SAFETY: the object has room at its end. What can be destroyed has a place for data.
            unsafe {
                write(base, DATA + 8, base + DATA + 0x20);
                write(base, DATA + 0x25, u8::from(is_target(number(base))));
            }
            base + DATA
        };
        0x1_4015_4180 (what: usize, is_against: bool) => note(Deed::SetAgainstRecordInVats {
            what: thing(number(what)),
            is_against,
        });
        0x1_40d8_9db0 (who: usize) -> bool => facts::whether(key::IS_KNOCKED_DOWN, number(who), 0);
        0x1_40d8_9c60 (who: usize) -> bool => facts::whether(key::CAN_MOVE, number(who), 0);
        0x1_40da_6a40 (who: usize, _: u32, _: usize, _: f32) => note(Deed::Stagger(actor(number(who))));
    }
}

pub fn is_target(base: u32) -> bool {
    facts::whether(key::IS_TARGET, base, 0)
}

pub fn relationship(people: [u32; 2]) -> Level {
    Level::ALL[facts::below(key::RELATIONSHIP, people[0], people[1], 9) as usize]
}

pub fn crime_faction(number: u32) -> u32 {
    facts::form(key::CRIME_FACTION, number, 0, kind::FACTION)
}

pub fn member_near(faction: u32) -> u32 {
    facts::actor(key::MEMBER, faction, 0)
}

/// What a faction remembers of the player.
fn note_remembered(faction: usize, flag: u32, is_remembered: bool) {
    let crime = match flag {
        0x10 => Remembered::Attack,
        0x20 => Remembered::Murder,
        other => panic!("nobody expects the flag {other:#x}"),
    };
    note(Deed::SetRemembered { faction: link(number(faction)), crime, is_remembered });
}

fn about_factions() -> [StandIn; 32] {
    stand_ins! {
        0x1_40da_3ac0 (who: usize, faction: usize, rank: i8) => note(Deed::SetFactionRank {
            who: actor(number(who)),
            faction: link(number(faction)),
            rank,
        });
        0x1_40da_3d60 (who: usize, faction: usize, by: i8, is_player: bool) => {
            assert_eq!(is_player, number(who) == facts::PLAYER);
            note(Deed::ChangeFactionRank { who: actor(number(who)), faction: link(number(faction)), by });
        };
        0x1_40da_4600 (who: usize, faction: usize, rank: i8) => note(Deed::JoinFaction {
            who: actor(number(who)),
            faction: link(number(faction)),
            rank,
        });
        0x1_40da_4780 (who: usize, faction: usize) => note(Deed::LeaveFaction {
            who: actor(number(who)),
            faction: link(number(faction)),
        });
        0x1_40d7_eda0 (who: usize, faction: usize) => note(Deed::SetCrimeFaction {
            who: actor(number(who)),
            faction: link(number(faction)),
        });
        0x1_40da_4320 (who: usize) -> usize => address(memory::base(number(who)));
        0x1_4014_8a20 (_: usize, _: u32) -> bool => false;
        0x1_4014_8010 (_: usize, _: usize) => ();
        0x1_4009_6db0 (extra: usize) -> usize => extra;
        0x1_400b_d740 (_: usize, _: usize) => ();
        0x1_40da_3740 (who: usize) => note(Deed::LeaveAllFactions(actor(number(who))));
        0x1_405a_5940 (of: usize, other: usize, to: i32) => note(Deed::SetLiking {
            of: link(number(of)),
            other: link(number(other)),
            to,
        });
        0x1_405a_5980 (of: usize, other: usize, by: i32) => note(Deed::ChangeLiking {
            of: link(number(of)),
            other: link(number(other)),
            by,
        });
        0x1_405a_59b0 (of: usize, other: usize, to: u32) => note(Deed::SetAttitude {
            of: link(number(of)),
            other: link(number(other)),
            to: attitude(to),
        });
        0x1_40f0_f410 (_: usize) => note(Deed::ForgetAttitudes);
        0x1_405a_61c0 (faction: usize, flag: u32, is_set: bool) => note_remembered(faction, flag, is_set);
        0x1_405a_55c0 (faction: usize, is_enemy: bool, forgets: bool) => {
            assert!(forgets);
            let faction = link(number(faction));
            note(if is_enemy { Deed::MakeEnemy(faction) } else { Deed::MakePeace(faction) });
        };
        0x1_40da_39b0 (who: usize) => note(Deed::MakePeaceForAllOf(actor(number(who))));
        0x1_4058_8c20 (one: usize, other: usize) -> u32 => relationship([number(one), number(other)]) as u32;
        0x1_4058_8910 (one: usize, other: usize, level: u32) => note(Deed::SetRelationship {
            people: [link(number(one)), link(number(other))],
            level: Level::ALL[level as usize],
        });
        0x1_40da_36e0 (who: usize, other: usize) => note(Deed::ForgetAttitudeTo {
            who: actor(number(who)),
            other: actor(number(other)),
        });
        0x1_407e_7840 (event: usize, one: usize, other: usize, before: i32, now: i32) -> usize => {
            note(Deed::TellRelationship {
                people: [actor(number(one)), actor(number(other))],
                before: Level::from_rank(before),
                now: Level::from_rank(now),
            });
            event
        };
        0x1_4038_ad70 () -> usize => address(0xc4_01);
        0x1_407e_d840 (_: usize, _: u32, _: usize) => ();
        0x1_40d7_ed10 (who: usize) -> usize => address(crime_faction(number(who)));
        0x1_40d8_5010 (who: usize, resists: bool, faction: usize) => {
            assert!(resists);
            note(Deed::ResistArrest { about: actor(number(who)), faction: some(number(faction), link) });
        };
        0x1_40d8_3c20 (victim: usize, attacker: usize, _: bool) => note(Deed::AlarmAboutAttack {
            victim: actor(number(victim)),
            attacker: actor(number(attacker)),
        });
        // SAFETY: the game passes room for a handle.
        0x1_40f0_8160 (_: usize, handle: usize, faction: usize, _: bool, _: bool) -> usize => unsafe {
            write(handle, 0, member_near(number(faction)));
            handle
        };
        0x1_40d8_4a60 (who: usize, trespasser: usize, _: usize, _: i32) => note(Deed::AlarmAboutTrespasser {
            who: actor(number(who)),
            trespasser: actor(number(trespasser)),
        });
        0x1_40d8_28f0 (thief: usize, what: usize) => note(Deed::AlarmAboutTheft {
            thief: actor(number(thief)),
            thing: thing(number(what)),
        });
        0x1_40e4_47f0 (process: usize) -> bool => facts::whether(key::IS_ARRESTED, number(process), 0);
        0x1_40e4_47d0 (process: usize, _: bool) => note(Deed::EndArrest(actor(number(process))));
    }
}

fn about_things() -> [StandIn; 31] {
    stand_ins! {
        0x1_4008_6740 (extra: usize, of: usize, _: usize) => note(Deed::SetOwner {
            what: thing(number(extra)),
            owner: Some(owner(of)),
        });
        0x1_403b_33d0 (cell: usize, of: usize) => note(Deed::SetOwnerOfCell {
            cell: link(number(cell)),
            owner: owner(of),
        });
        0x1_4009_4860 (extra: usize) => note(Deed::SetOwner { what: thing(number(extra)), owner: None });
        0x1_4008_a430 (_: usize) -> usize => 0;
        0x1_4008_b350 (_: usize) -> u16 => 1;
        0x1_403f_dc40 (_: usize) -> u16 => 1;
        0x1_4015_bdb0 (list: usize, _: u16, count: u16) => FROM_LIST.set(Some((number(list), count.into())));
        // SAFETY: the game passes a list of things, each of which begins with what it is and how many.
        0x1_403f_cbb0 (to: usize, things: usize, is_silent: bool, from: usize) => unsafe {
            note_things(to, things, is_silent, from);
        };
        0x1_40ca_6d90 (_: usize, _: usize) -> bool => false;
        0x1_412b_9820 (_: usize, _: usize) => ();
        0x1_404c_8b50 (question: usize, what: usize, _: usize, answer: usize) -> bool => {
            // SAFETY: a question begins with whom it is about, and the game passes room for the answer.
            unsafe { write(answer, 0, memory::carried(number(read(question, 0)), number(what)) as f32) };
            true
        };
        0x1_403f_b100 (who: usize, what: usize, _: usize) -> bool => wears(number(who), number(what));
        0x1_40c6_b2c0 (who: usize, what: usize, _: bool) => note(Deed::DispelFrom {
            who: actor(number(who)),
            what: form(what),
        });
        0x1_40e7_00a0 (_: usize, who: usize, _: bool) => note(Deed::ReplaceWorn(actor(number(who))));
        0x1_403f_e6d0 (from: usize, to: usize, keeps_owners: bool) => note(Deed::MoveAllItems {
            from: thing(number(from)),
            to: some(number(to), thing),
            keeps_owners,
        });
        0x1_40ea_4b10 (_: usize, what: usize) => note(Deed::UpdateQuestTargets(thing(number(what))));
        0x1_403f_cb00 (from: usize, to: usize, _: bool, _: bool) => note(Deed::CopyAllItems {
            from: thing(number(from)),
            to: some(number(to), thing),
        });
        0x1_400e_3d80 (_: usize, what: usize) => note(Deed::ReloadModel(thing(number(what))));
        // SAFETY: an item begins with what it is.
        0x1_401a_6c20 (item: usize, _: u32) -> bool => wears(number(item), number(unsafe { read(item, 0) }));
        // SAFETY: as above.
        0x1_401a_61d0 (item: usize) -> u16 => memory::carried(number(item), number(unsafe { read(item, 0) })) as u16;
        0x1_403f_bb00 (to: usize, what: usize) => note(Deed::AddOne { to: actor(number(to)), what: form(what) });
        0x1_40e1_bcd0 (
            _: usize, who: usize, what: usize, _: u32, count: u32, _: usize, _: bool, is_fixed: bool
        ) -> bool => {
            // SAFETY: what is put on begins with what it is.
            note(Deed::Equip { who: actor(number(who)), what: form(unsafe { read(what, 0) }), count, is_fixed });
            true
        };
        0x1_40e1_1710 (_: usize, hand: u32) -> usize => hand as usize;
        0x1_40e1_c0b0 (
            _: usize, who: usize, what: usize, _: u32, slot: usize, _: u32, _: bool, is_forbidden: bool
        ) -> bool => {
            // SAFETY: as above.
            let what = form(unsafe { read(what, 0) });
            note(Deed::Unequip { who: actor(number(who)), what, hand: slot as u32, is_forbidden });
            true
        };
        0x1_40ae_1e90 (line: usize, _: usize, _: bool, _: bool) => {
            // SAFETY: the game passes a text.
            let line = unsafe { text(line) };
            note_notice(&line);
        };
        0x1_40ea_0630 (_: usize) => note(Deed::UpdatePlayersBody);
        0x1_4016_9c70 (base: usize, caps: i32) => note(Deed::SetWorth { base: form(base), caps });
        0x1_4126_4f40 (who: usize, _: u32, _: u32) => note(Deed::OpenItemsOf(actor(number(who))));
        0x1_4015_d3d0 (_: usize, list: usize, level: u16, count: u16, what: usize) => note(Deed::AddToList {
            list: form(list),
            what: form(what),
            level,
            count,
        });
        0x1_4015_d1e0 (list: usize) => note(Deed::RevertList(form(list)));
        0x1_400d_8290 (_: usize, _: usize) => ();
    }
}

/// # Safety
///
/// The second has to be a list of things.
unsafe fn note_things(to: usize, things: usize, is_silent: bool, from: usize) {
    // SAFETY: the caller vouches for it.
    let (first, count): (usize, u32) = unsafe { (read(things, 8), read(things, 0x18)) };
    let (what, count) = match FROM_LIST.take() {
        Some(taken) => {
            assert_eq!(taken.0, number(from));
            taken
        }
        None if count == 0 => return,
        // SAFETY: there is one.
        None => unsafe { (number(read(first, 0)), read(first, 0x10)) },
    };
    if count != 0 {
        note(Deed::AddItems { to: thing(number(to)), what: FormId(what), count, is_silent });
    }
}

/// Lines for the player have the name of something, and then words from settings, which are numbers here.
fn note_notice(line: &str) {
    let (name, words) = line.split_once(' ').unwrap();
    let what = FormId(u32::from_str_radix(&name[1..], 16).unwrap());
    let notice = match words {
        LEARNED => Notice::Learned,
        EQUIPPED => Notice::Equipped,
        other if other.strip_suffix('.') == Some(UNEQUIPPED) => Notice::Unequipped,
        other => panic!("nobody expects {other:?}"),
    };
    note(Deed::Announce { what, notice });
}

/// The words of settings that the game puts behind a name.
pub const LEARNED: &str = "learned";
pub const EQUIPPED: &str = "equipped";
pub const UNEQUIPPED: &str = "unequipped";

fn about_magic() -> [StandIn; 20] {
    stand_ins! {
        0x1_40e1_0890 (who: usize, spell: usize) -> bool => {
            note(Deed::AddSpell { who: actor(number(who)), spell: form(spell) });
            works()
        };
        0x1_40e1_0a60 (who: usize, spell: usize) -> bool => {
            note(Deed::RemoveSpell { who: actor(number(who)), spell: form(spell) });
            works()
        };
        0x1_40e1_3c90 (who: usize, source: u32, spell: usize) => note(Deed::ChooseSpell {
            who: actor(number(who)),
            spell: some(number(spell), FormId),
            source,
        });
        0x1_40c6_3910 (caster: usize, _: bool) => {
            let by = thing(number(caster));
            note(if part(caster) == EXTRA_CASTER {
                Deed::InterruptCasting(by)
            } else {
                Deed::InterruptSource { by, source: source(caster) }
            });
        };
        0x1_40e1_3670 (who: usize, _: bool) => note(Deed::InterruptCasting(thing(number(who))));
        0x1_4008_0680 (extra: usize, _: u8) -> usize => whole(extra) + EXTRA_CASTER;
        0x1_40e1_38d0 (who: usize, at: usize) -> bool => {
            note(Deed::CastWithBothHands { who: actor(number(who)), at: some(number(at), thing) });
            true
        };
        0x1_40c6_b910 (who: usize, _: bool) => note(Deed::DispelAll(actor(number(who))));
        0x1_40c6_cc90 (what: usize) => note(Deed::CheckSpellConditions(thing(number(what))));
        0x1_40e1_c040 (_: usize, who: usize, spell: usize, source: u32) => note(Deed::EquipSpell {
            who: actor(number(who)),
            spell: form(spell),
            source,
        });
        0x1_40da_6200 (who: usize, perk: usize, _: bool) => note(Deed::AddPerk {
            who: actor(number(who)),
            perk: link(number(perk)),
        });
        0x1_40da_6600 (who: usize, perk: usize) -> u8 => perk_rank(number(who), number(perk));
        0x1_40da_6310 (who: usize, perk: usize) => note(Deed::RemovePerk {
            who: actor(number(who)),
            perk: link(number(perk)),
        });
        0x1_4051_4e50 (
            on: usize, model: usize, seconds: f32, toward: usize, is_on_camera: bool, turns_with_object: bool
        ) -> usize => {
            note(Deed::ShowModel {
                on: thing(number(on)),
                model: link(number(model)),
                seconds,
                toward: some(number(toward), thing),
                hangs: Hanging { is_on_camera, turns_with_object },
            });
            0
        };
        0x1_4042_2180 (on: usize, shader: usize, seconds: f32, toward: usize) -> usize => {
            // A shader that is none does nothing.
            if shader != 0 {
                let toward = some(number(toward), thing);
                note(Deed::ShowShader { on: thing(number(on)), shader: form(shader), seconds, toward });
            }
            0
        };
        0x1_40f0_e180 (_: usize, on: usize, model: usize) => note(Deed::HideModel {
            on: thing(number(on)),
            model: link(number(model)),
        });
        0x1_40f0_e060 (_: usize, on: usize, shader: usize) => if shader != 0 {
            note(Deed::HideShader { on: thing(number(on)), shader: form(shader) });
        };
        0x1_4007_b900 () -> f32 => strengths()[1];
        0x1_4007_b910 () -> f32 => strengths()[0];
        0x1_40e7_8010 (process: usize, strength: f32) => note(Deed::SetBending {
            who: actor(number(process)),
            strength,
        });
    }
}

pub fn perk_rank(who: u32, perk: u32) -> u8 {
    facts::below(key::PERK_RANK, who, perk, 3) as u8
}

fn about_looks() -> [StandIn; 15] {
    /// Above this, somebody is seen so much at once, and below it they fade to it.
    const AT_ONCE: f32 = 2.0;

    stand_ins! {
        0x1_40e7_7fd0 (process: usize, part: f32) => {
            let fades = part < AT_ONCE;
            let part = if fades { part } else { part - AT_ONCE };
            note(Deed::SetVisible { who: actor(number(process)), part, fades });
        };
        0x1_40db_6ba0 (who: usize, race: usize, _: bool, _: bool) => note(Deed::SetRace {
            who: actor(number(who)),
            race: some(number(race), link),
        });
        0x1_40d8_a1f0 (who: usize, _: bool, _: u32, _: bool, _: u32) => note(Deed::MakeBodyAnew(actor(number(who))));
        0x1_4005_2af0 (base: usize, name: usize) => {
            // SAFETY: the game passes the name of a message.
            let message = u32::from_str_radix(&unsafe { text(name) }[1..], 16).unwrap();
            note(Deed::SetName { base: form(base), message: FormId(message) });
        };
        0x1_40b4_2c40 (who: usize, mode: u32) => note(Deed::OpenLooksMenu { who: some(number(who), thing), mode });
        0x1_403b_49a0 (cell: usize) -> usize => {
            if facts::whether(key::HAS_PHYSICS, number(cell), 0) { cell } else { 0 }
        };
        0x1_40d1_a130 (
            _: usize, from: usize, impacts: usize, node: usize, direction: *const [f32; 3], length: f32,
            turns_with_node: bool, is_local: bool
        // SAFETY: the game passes texts and a direction.
        ) -> bool => unsafe {
            let (impacts, node, direction) = (text(impacts), text(node), *direction);
            let from = thing(number(from));
            note(Deed::ShowImpact(Impact { from, impacts, node, direction, length, turns_with_node, is_local }));
            works()
        };
        // SAFETY: the game passes interned texts and room for both.
        0x1_416a_7500 (request: usize, event: usize, file: usize) -> usize => unsafe {
            write(request, 0, read::<usize>(event, 0));
            write(request, 8, read::<usize>(file, 0));
            write(request, 0x10, 0_usize);
            request
        };
        // SAFETY: the stand-in above has written it.
        0x1_4051_50c0 (behavior: usize, request: usize) => unsafe {
            let (event, file) = (interned(request), interned(request + 8));
            note(Deed::SendAnimationFile { to: actor(number(behavior)), event, file });
        };
        // SAFETY: the game passes the place of a behavior, and texts.
        0x1_40f9_2a20 (behavior: usize, event: usize, with: usize) -> bool => unsafe {
            let of = thing(number(read(behavior, 0)));
            note(Deed::TellAnimation { of, event: text(event), with: text(with) });
            works()
        };
        0x1_4160_8610 (behavior: usize, name: usize) -> bool =>
            // SAFETY: the game passes an interned text.
            facts::whether(key::IS_DRIVEN, number(behavior), hash(&unsafe { interned(name) }));
        // SAFETY: the game passes the place of a request: the name, three words and whether it worked.
        0x1_4051_4320 (behavior: usize, request: usize) => unsafe { set_variable(behavior, request) };
        0x1_4016_a990 (_: usize, _: usize, who: usize) => note(Deed::ShowHurtLegs(actor(number(who))));
        0x1_40f1_e880 (_: usize) => ();
        0x1_4016_a880 (_: usize) => ();
    }
}

/// # Safety
///
/// The second has to be the request of `SetAnimGraphVar`.
unsafe fn set_variable(behavior: usize, request: usize) {
    const HAS_WORKED: usize = 0x20;
    // SAFETY: the caller vouches for it. The request only has the place of the rest.
    unsafe {
        let request: usize = read(request, 0);
        let words = [8, 0x10, 0x18].map(|place| text(read(request, place)));
        note(Deed::SetAnimationVariable { of: thing(number(behavior)), name: interned(request), words });
        write(request, HAS_WORKED, works());
    }
}

fn about_behavior() -> [StandIn; 28] {
    stand_ins! {
        0x1_40d7_f980 (who: usize, _: bool, _: bool) => note(Deed::EvaluatePackage(actor(number(who))));
        0x1_40d7_f840 (who: usize) -> usize => address(package(number(who), 0));
        0x1_4008_b6a0 (extra: usize) -> usize => address(package(number(extra), 1));
        0x1_4071_7950 (package: usize, waits: bool) => note(Deed::SetWaiting { package: link(number(package)), waits });
        0x1_40e2_a770 (process: usize, step: u32) => {
            assert!(matches!(step, 2 | 3));
            // The game's own function would crash without one.
            if process != 0 {
                note(Deed::SetPatrolWaits { who: actor(number(process)), waits: step == 2 });
            }
        };
        // SAFETY: the game passes room for a handle.
        0x1_40e2_a230 (process: usize, handle: usize) -> usize => unsafe {
            write(handle, 0, if process == 0 { 0 } else { target(number(process)) });
            handle
        };
        0x1_40eb_18d0 (_: usize, who: usize) -> bool => facts::whether(key::IS_FOLLOWER, number(who), 0);
        0x1_40eb_1840 (_: usize) -> u32 => facts::below(key::FOLLOWERS, 0, 0, 4);
        0x1_40e3_d140 (process: usize, left: f32) => note(Deed::SetPackageTimer { who: actor(number(process)), left });
        0x1_40d8_c870 (who: usize, is_active: bool, _: bool) => {
            // SAFETY: an actor has this field, whose second bit says it.
            unsafe { write(who, ACTOR_FLAGS, read::<u32>(who, ACTOR_FLAGS) & !2 | u32::from(is_active) << 1) };
            note(Deed::SetActive { who: actor(number(who)), is_active });
        };
        0x1_40e4_52b0 (_: usize, who: usize, what: usize) => note(Deed::LookAt {
            who: actor(number(who)),
            what: thing(number(what)),
        });
        // Nobody is what it is set to if somebody stops.
        0x1_4008_a960 (extra: usize, handle: usize) => {
            // SAFETY: the game passes the place of a handle.
            if unsafe { read::<u32>(handle, 0) } == 0 {
                note(Deed::StopLooking(actor(number(extra))));
            }
        };
        0x1_40da_fad0 (who: usize, at: *const f32) => {
            // SAFETY: the game passes a position, whose first number is that of whoever is there.
            let what = unsafe { at.read_unaligned() } as u32;
            note(Deed::Face { who: actor(number(who)), what: thing(what) });
        };
        0x1_40e4_6320 (_: usize, _: usize) => ();
        0x1_403f_4c10 (_: usize, _: bool) => ();
        0x1_40e4_5500 (_: usize, _: usize) => ();
        0x1_40da_fed0 (who: usize) => note(Deed::StopFacing(actor(number(who))));
        0x1_405a_b170 (_: usize, who: usize, _: usize, _: u32) -> usize => {
            note(Deed::PlayAnyIdle(actor(number(who))));
            0
        };
        // SAFETY: the game passes a text.
        0x1_4015_2eb0 (name: usize) -> usize => address(idle(&unsafe { text(name) }));
        0x1_40e3_5510 (_: usize, who: usize, _: u32, idle: usize, _: bool, with: usize) -> bool => {
            let who = actor(number(who));
            note(Deed::PlayIdle { who, idle: link(number(idle)), with: some(number(with), thing) });
            works()
        };
        0x1_40d8_a0d0 (who: usize, is_restrained: bool) => note(Deed::SetRestrained {
            who: actor(number(who)),
            is_restrained,
        });
        0x1_40da_7170 (who: usize, is_teammate: bool, _: bool, _: u32) => note(Deed::SetTeammate {
            who: actor(number(who)),
            is_teammate,
        });
        0x1_40db_5250 (who: usize, mount: usize) -> bool => {
            note(Deed::Mount { who: actor(number(who)), mount: actor(number(mount)) });
            works()
        };
        0x1_4002_4370 (who: usize) -> bool => facts::whether(key::IS_MOUNTED, number(who), 0);
        0x1_40db_5740 (who: usize) -> bool => {
            note(Deed::Dismount(actor(number(who))));
            works()
        };
        0x1_4009_7d80 (extra: usize, handle: usize) => note(Deed::SetHorse {
            who: actor(number(extra)),
            // SAFETY: the game passes the place of a handle.
            horse: actor(unsafe { read(handle, 0) }),
        });
        0x1_40db_9ce0 (who: usize, limb: usize) => note(Deed::CrippleLimbs {
            of: actor(number(who)),
            // SAFETY: a limb has its condition here.
            condition: link(number(unsafe { read(limb, 0x100) })),
        });
        0x1_40da_8e60 (_: usize) -> usize => 0;
    }
}

/// A package that somebody has because of their schedule (0), or was given (1).
pub fn package(who: u32, which: u32) -> u32 {
    facts::form(key::HAS_PACKAGE, who, which, kind::PACKAGE)
}

/// What the package of somebody is about.
pub fn target(who: u32) -> u32 {
    if facts::whether(key::TARGET, who, 1) { facts::PLAYER } else { facts::reference(key::TARGET, who, 0) }
}

fn about_quests() -> [StandIn; 23] {
    stand_ins! {
        0x1_405d_70c0 (quest: usize, _: usize, is_immediate: bool) -> bool => {
            assert!(is_immediate);
            note(Deed::StartQuest(link(number(quest))));
            works()
        };
        0x1_405d_65c0 (quest: usize, is_enabled: bool) => {
            assert!(!is_enabled);
            note(Deed::StopQuest(link(number(quest))));
        };
        0x1_4137_5610 (_: usize, quest: usize, stage: u16) => note(Deed::SetStage { quest: link(number(quest)), stage });
        0x1_405d_69b0 (quest: usize, _: bool) => note(Deed::CompleteQuest(link(number(quest))));
        0x1_405d_76e0 (quest: usize) => note(Deed::ResetQuest(link(number(quest))));
        0x1_407f_9480 (_: usize, quest: usize) => note(Deed::BeginQuest(link(number(quest))));
        0x1_407f_9570 (_: usize, quest: usize) => note(Deed::EndQuest(link(number(quest))));
        0x1_405d_5fc0 (quest: usize, objective: u16) -> usize => {
            let place = memory::OBJECTIVES.iter().position(|&number| number == objective);
            place.map_or(0, |place| quest + memory::objective_part(place))
        };
        0x1_4057_7840 (objective: usize, state: u32) => note(Deed::SetObjective {
            quest: link(number(objective)),
            // SAFETY: the objects of objectives have their number here.
            objective: unsafe { read(objective, 0x1c) },
            to: STATES[state as usize],
        });
        0x1_405d_6110 (quest: usize) => note(Deed::CompleteObjectives(link(number(quest))));
        0x1_405d_61a0 (quest: usize) => note(Deed::FailObjectives(link(number(quest))));
        0x1_405d_96c0 (quest: usize, variable: usize) -> bool => {
            note(Deed::UpdateQuestText { quest: link(number(quest)), variable: some(number(variable), link) });
            variable != 0 && works()
        };
        0x1_401b_2e10 (objective: usize) -> *const c_void =>
            // SAFETY: as above.
            memory::text(objective_text(number(objective), unsafe { read(objective, 0x1c) }, 0));
        // SAFETY: the game passes one of the objectives that the player knows of, and room for a text.
        0x1_4056_84f0 (known: usize, line: usize) => unsafe {
            let (objective, instance): (usize, u32) = (read(known, 0), read(known, 8));
            write(line, 0, memory::text(objective_text(number(objective), read(objective, 0x1c), instance)));
        };
        // SAFETY: the game passes room for a text.
        0x1_4057_5430 (line: usize, quest: usize, instance: u32) => unsafe {
            write(line, 0, memory::text(quest_title(number(quest), instance)));
        };
        0x1_405f_8ef0 (stage: usize, entry: u32) -> usize => {
            let stages = memory::stages(number(stage));
            // SAFETY: a stage has its number here.
            let wanted: u16 = unsafe { read(stage, 0x18) };
            stages.iter().any(|&(number, entries, _)| number == wanted && entry < entries).into()
        };
        // SAFETY: the game passes room for a pointer. What it gets is kept for as long as the test runs.
        0x1_4004_4040 (line: usize, text: usize, _: u32) => unsafe { write(line, 0, text) };
        0x1_41b0_f2e0 (_: usize, _: usize, _: bool) => ();
        // SAFETY: the game passes room for a text, a format and what fits to it.
        0x1_4006_e490 (line: usize, words: usize, a: usize, b: usize, c: usize, d: usize) => unsafe {
            write(line, 0, memory::text(format(words, [a, b, c, d])));
        };
        // SAFETY: the game passes room for the text, its size, a format and what fits to it.
        0x1_4004_31d0 (line: usize, size: usize, words: usize, a: usize) => unsafe {
            let words = format(words, [a, 0, 0, 0]);
            assert!(words.len() < size);
            write(line, words.len(), 0_u8);
            ptr::copy_nonoverlapping(words.as_ptr(), ptr::with_exposed_provenance_mut(line), words.len());
        };
        // SAFETY: the game passes two texts, of which the first grows.
        0x1_4006_e150 (line: usize, more: usize) => unsafe {
            write(line, 0, memory::text(text(read(line, 0)) + &text(more)));
        };
        // SAFETY: what starts out as a place is empty, and then has what it is.
        0x1_4072_64f0 (place: usize) -> usize => unsafe {
            write(place, 0, 0_usize);
            place
        };
        // SAFETY: the game passes room for a pointer.
        0x1_4072_6850 (place: usize, what: usize) => unsafe { write(place, 0, what) };
    }
}

pub fn objective_text(quest: u32, objective: u16, instance: u32) -> String {
    format!("text {quest:x} {objective} {instance}")
}

pub fn quest_title(quest: u32, instance: u32) -> String {
    format!("title {quest:x} {instance}")
}

/// What the player can do, by the numbers of the two lists in which the game has it.
const USUAL_CONTROLS: [(u32, Controls); 5] = [
    (0x401, Controls::MOVE),
    (0x40, Controls::FIGHT),
    (2, Controls::LOOK),
    (0x80, Controls::SNEAK),
    (0x100, Controls::MENUS),
];
const OTHER_CONTROLS: [(u32, Controls); 5] = [
    (8, Controls::SWITCH_VIEW),
    (1, Controls::JOURNAL),
    (2, Controls::ACTIVATE),
    (0x10, Controls::VATS),
    (0x20, Controls::FAVORITES),
];

thread_local! {
    /// The controls that a command has named so far, and whether they are to be on.
    static CONTROLS: Cell<Option<(Controls, bool)>> = const { Cell::new(None) };
}

/// The command calls one function for each of its two lists, if there is something in it.
fn add_controls(bits: u32, names: [(u32, Controls); 5], are_on: bool) {
    let meant = names.into_iter().filter(|(bit, _)| bits & bit != 0);
    assert_eq!(meant.clone().map(|(bit, _)| bit).sum::<u32>(), bits);
    let (before, _) = CONTROLS.get().unwrap_or_default();
    CONTROLS.set(Some((before | meant.map(|(_, control)| control).collect(), are_on)));
}

/// Notes the controls that a command has named.
pub fn note_controls(are_on: bool) {
    let (controls, was_on) = CONTROLS.take().unwrap_or((Controls::empty(), are_on));
    assert_eq!(was_on, are_on);
    note(Deed::SetControls { controls, are_on });
}

fn about_player() -> [StandIn; 9] {
    stand_ins! {
        // SAFETY: the game passes room for a layer.
        0x1_41b2_0a70 (_: usize, layer: usize, _: usize) => unsafe { write(layer, 0, address(0xc5_01)) };
        0x1_41b2_1ea0 (_: usize, _: u32, bits: u32, are_on: bool, _: u32) => add_controls(bits, USUAL_CONTROLS, are_on);
        0x1_41b2_1fc0 (_: usize, _: u32, bits: u32, are_on: bool, _: u32) => add_controls(bits, OTHER_CONTROLS, are_on);
        0x1_40eb_1dc0 (_: usize, is_driven: bool) => note(Deed::SetPlayerDriven(is_driven));
        0x1_40e9_9540 (_: usize, hours: i32) => note(Deed::Sleep { hours });
        0x1_4030_6340 (activator: usize, who: usize) => note(Deed::SetVoiceOfActivator {
            activator: form(activator),
            actor: some(number(who), actor),
        });
        0x1_4040_c750 (what: usize, by: usize) => note(Deed::Activate {
            what: thing(number(what)),
            by: thing(number(by)),
        });
        0x1_4072_65f0 (_: usize) => ();
        0x1_4009_6c10 (_: usize) => ();
    }
}
