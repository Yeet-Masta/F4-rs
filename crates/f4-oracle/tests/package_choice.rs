//! Which package people have: the game and `f4_ai::packages::choose` go through the same days with the same people.
//!
//! The game makes its people, their processes and its own packages itself, and has the packages and the lists of the
//! owner's plugin. What it asks the world is answered by the same made-up [`Facts`] as on our side.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::c_void,
    fs,
    sync::{Arc, MutexGuard, Once, OnceLock},
};

use f4_ai::packages::{
    choose::{
        Asked, Before, Candidates, Chosen, Closeness, CommandKind, CommandMode, Content, Date, DoneToday, Errand,
        Errands, MadePackage, Marks, Moment, Occasion, Posture, Priority, Request, Surroundings, Timing, missed,
    },
    inputs::{Inputs, Subject, made::wait_for_dialogue, older::Older},
    made::{Archive, CrimeMark},
    places::{self, Presence, Space, Spot},
    rules::{
        self, Circumstances,
        flags::{Flags, Interruption},
        kind::{Action, Kind, Parts},
        schedule::{self, Weekday},
    },
    tree::{
        Progress,
        saves::{Keeper, Remembered},
    },
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    alias::AliasGifts,
    cell::Cell,
    condition::Conditions,
    keyword::Keyword,
    list::FormList,
    load_order::{Plugin, Slot},
    package::{Package, PackageTarget, PlaceChoice, Schedule, TargetChoice},
    person::{Person, SpecialPackages},
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
    world::World,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{Reference, ReferenceKey, References};
use glam::Vec3;

/// Where an object of the game is, or 0.
type Object = usize;

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read numbers and addresses of objects that the game or the tests made.
    unsafe { GameForm { address: object }.get(offset) }
}

fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Room that is never freed, filled with zeros.
fn room(words: usize) -> Object {
    Box::leak(vec![0_u64; words].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// What happens in the world of a test at some moment, apart from the person's own errands.
#[derive(Clone, Copy, Debug)]
struct Facts {
    /// Decides which conditions are true.
    seed: u32,
    now: schedule::Moment,
    closeness: Closeness,
    posture: Posture,
    has_model: bool,
    waits: bool,
    is_in_scene: bool,
    is_moving: bool,
    is_with_player: bool,
    has_fight: bool,
    is_fight_over: bool,
    ignores_fights: bool,
    opponent: FormId,
    is_immobile: bool,
    takes_commands: bool,
    is_at_goal: bool,
    is_player_in_fight: bool,
    is_menu_open: bool,
    position: [f32; 3],
    seconds: f32,
}

/// What both sides want to have done. The names are those of [`Request`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    Announce(FormId, Moment),
    Stop(u32),
    ForgetDoings,
    ForgetLeader,
    UnlockDoors,
    ReconsiderCombat,
    TellFight,
    LookAway,
    LookAtPlayer,
    StopShooting,
    TakeWeapon,
    Dress(bool),
    EndConversation,
    LeaveFurniture,
    ForgetMount,
    StopFighting,
    EndSceneAction,
    WaitForPlayer(bool),
    StopWay,
    Obey,
    GiveUpCommand,
}

thread_local! {
    static FACTS: RefCell<Option<Facts>> = const { RefCell::new(None) };
    static LINES: RefCell<Vec<Line>> = const { RefCell::new(Vec::new()) };
    /// The forms that the game finds by number.
    static KNOWN: RefCell<HashMap<u32, Object>> = RefCell::default();
    /// The list of numbers in a save.
    static SAVED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn facts() -> Facts {
    FACTS.with_borrow(|facts| facts.unwrap())
}

fn note(line: Line) {
    LINES.with_borrow_mut(|lines| lines.push(line));
}

/// Whether the conditions of a package are true now.
fn holds(package: FormId) -> bool {
    !(package.0 ^ facts().seed).wrapping_mul(0x9e37_79b1).rotate_left(9).is_multiple_of(3)
}

fn id_of(form: Object) -> FormId {
    if form == 0 { FormId(0) } else { FormId(read(form, 0x14)) }
}

/// What stands in for functions of the game.
mod stand_ins {
    use super::*;

    /// Where a package has its conditions.
    const CONDITIONS: usize = 0x60;

    pub extern "win64" fn hold(conditions: Object, _: Object) -> bool {
        holds(id_of(conditions - CONDITIONS))
    }
    pub extern "win64" fn find_form(id: u32) -> Object {
        KNOWN.with_borrow(|known| known.get(&id).copied().unwrap_or(0))
    }
    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn posture(_: Object) -> u32 {
        match facts().posture {
            Posture::Free => 0,
            Posture::Sits => 3,
            Posture::Sleeps => 7,
            Posture::Changes => 4,
        }
    }
    pub extern "win64" fn is_sitting(_: Object, _: bool) -> bool {
        facts().posture != Posture::Free
    }
    pub extern "win64" fn scene(_: Object) -> usize {
        facts().is_in_scene.into()
    }
    pub extern "win64" fn is_moving(_: Object) -> bool {
        facts().is_moving
    }
    pub extern "win64" fn model(_: Object) -> usize {
        // The game also asks while it makes somebody.
        FACTS.with_borrow(|facts| facts.is_some_and(|facts| facts.has_model)).into()
    }
    pub extern "win64" fn actor_value(_: Object, _: Object) -> f32 {
        if facts().waits { 1.0 } else { 0.0 }
    }
    pub extern "win64" fn set_actor_value(_: Object, _: Object, value: f32) {
        note(Line::WaitForPlayer(value > 0.0));
    }
    pub extern "win64" fn fights_player(_: Object, _: Object) -> bool {
        false
    }
    pub extern "win64" fn unlock_doors() {
        note(Line::UnlockDoors);
    }
    pub extern "win64" fn announce(package: u32, _: Object, moment: u32) {
        let moment = [Moment::Begins, Moment::Ends, Moment::Changes][moment as usize];
        note(Line::Announce(FormId(package), moment));
    }
    pub extern "win64" fn reconsider_combat(_: Object, _: Object, _: Object) {
        note(Line::ReconsiderCombat);
    }
    pub extern "win64" fn tell_fight(_: Object, _: Object) {
        note(Line::TellFight);
    }
    pub extern "win64" fn look_away(_: Object) {
        note(Line::LookAway);
    }
    pub extern "win64" fn look_at(_: Object, _: Object, _: Object) {
        note(Line::LookAtPlayer);
    }
    pub extern "win64" fn stop_shooting(_: Object, _: Object) {
        note(Line::StopShooting);
    }
    pub extern "win64" fn take_weapon(_: Object) {
        note(Line::TakeWeapon);
    }
    pub extern "win64" fn dress(_: Object, with_weapon: bool, _: bool) {
        note(Line::Dress(with_weapon));
    }
    pub extern "win64" fn end_conversation(_: Object) {
        note(Line::EndConversation);
    }
    pub extern "win64" fn leave_furniture(_: Object, _: bool, _: bool, _: bool) {
        note(Line::LeaveFurniture);
    }
    pub extern "win64" fn forget_mount(_: Object) {
        note(Line::ForgetMount);
    }
    pub extern "win64" fn forget_leader(_: Object, _: Object) {
        note(Line::ForgetLeader);
    }
    /// What the game does when it forgets the doings of somebody always begins with this, or nearly so.
    pub extern "win64" fn clear_head_track(_: Object, _: Object, _: bool) {
        note(Line::ForgetDoings);
    }
    pub extern "win64" fn stop_fighting(_: Object) {
        note(Line::StopFighting);
    }
    pub extern "win64" fn end_scene_action(_: Object, _: u32) {
        note(Line::EndSceneAction);
    }
    pub extern "win64" fn stop_way(_: Object) {
        note(Line::StopWay);
    }
    pub extern "win64" fn obey(_: Object, _: Object) {
        note(Line::Obey);
    }
    pub extern "win64" fn give_up(_: Object, _: bool) {
        note(Line::GiveUpCommand);
    }
    /// Stands for `GetDistanceFromReference`.
    pub extern "win64" fn distance(_: Object, _: Object, _: bool, _: bool) -> f32 {
        if facts().is_at_goal { 400.0 } else { 400.5 }
    }
    /// Stands for `VisitProcedureTree`, which has tests of its own. All steps are done.
    pub extern "win64" fn all_steps() -> bool {
        true
    }
    pub extern "win64" fn no_request(_: Object, request: &mut Object) {
        *request = 0;
    }
    /// Somebody who moves, for what the game does not do with them here.
    pub extern "win64" fn mover(actor: Object) -> Object {
        actor
    }
    pub extern "win64" fn place_of_number(_: Object, number: u32) -> u32 {
        if number == 0 {
            return 0;
        }
        SAVED.with_borrow_mut(|saved| {
            let place = saved.iter().position(|&other| other == number).unwrap_or_else(|| {
                saved.push(number);
                saved.len() - 1
            });
            place as u32 + 1
        })
    }
    pub extern "win64" fn number_at_place(_: Object, place: u32) -> u32 {
        if place == 0 { 0 } else { SAVED.with_borrow(|saved| saved[place as usize - 1]) }
    }
    pub extern "win64" fn is_menu_open(_: Object, _: usize) -> bool {
        facts().is_menu_open
    }
    /// A number for a form that the game makes while it loads.
    pub extern "win64" fn new_number(_: Object) -> u32 {
        0xff10_0000
    }
    pub extern "win64" fn add_change(_: Object, _: u32) -> bool {
        true
    }
}

/// Where the game has its own objects.
mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    pub const DATA_HANDLER: usize = 0x1_458c_f080;
    pub const CALENDAR: usize = 0x1_458d_0ac0;
    pub const SAVES: usize = 0x1_45a7_3360;
    pub const SAVING: usize = 0x1_45a7_35c8;
    pub const TRAVEL_PACKAGE: usize = 0x1_459d_ba98;
    pub const ACTIVATE_PACKAGE: usize = 0x1_459d_bad0;
    pub const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
}

/// Where things are in the game's objects.
mod field {
    /// Of an actor.
    pub const EXTRA: usize = 0x100;
    pub const CELL: usize = 0xb8;
    pub const POSITION: usize = 0xd0;
    pub const ANGLE: usize = 0xc0;
    pub const BASE: usize = 0xe0;
    pub const ASKED: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const FIGHT: usize = 0x328;
    pub const OPPONENT: usize = 0x380;
    pub const RACE: usize = 0x418;
    pub const SCENE_FLAGS: usize = 0x43c;
    /// Of a process.
    pub const CURRENT: usize = 0x18;
    pub const TARGET: usize = 0xbc;
    pub const MARKS: usize = 0xde;
    pub const LEVEL: usize = 0xdf;
    pub const IGNORES_FIGHTS: usize = 0xe1;
    pub const IS_BEING_PLACED: usize = 0xe6;
    /// Of a process that the game looks at closely.
    pub const INTERRUPTION: usize = 0x60;
    pub const PLAYS_END: usize = 0x4a4;
    /// Of one that it looks at very closely.
    pub const UNTIL_CHECK: usize = 0x378;
    pub const UNTIL_STEP: usize = 0x380;
    pub const STAYS_FOR: usize = 0x3f8;
    pub const COMMAND_PACKAGE: usize = 0x430;
    pub const COMMAND: usize = 0x55c;
    pub const LISTENS: usize = 0x575;
    pub const IS_IN_WORKSHOP: usize = 0x576;
    pub const GOES_ON: usize = 0x577;
}

/// The game, in which others answer as above.
fn made_up_game() -> MutexGuard<'static, Game> {
    use stand_ins as it;
    const REGISTER_HANDLES: usize = 0x1_40d4_d320;
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
    /// The table of functions that actors have for their values.
    const ACTOR_VALUES: usize = 0x1_42d3_feb8;
    let replaced: &[(usize, *const c_void)] = &[
        (0x1_4072_afe0, it::hold as *const c_void),
        (0x1_4015_2c90, it::find_form as *const c_void),
        (0x1_40dc_2ac0, it::posture as *const c_void),
        (0x1_40d7_9b00, it::is_sitting as *const c_void),
        (0x1_40d7_2f00, it::scene as *const c_void),
        (0x1_40db_86e0, it::is_moving as *const c_void),
        (0x1_4040_5e50, it::model as *const c_void),
        (0x1_40df_f960, it::fights_player as *const c_void),
        (0x1_4011_25e0, it::unlock_doors as *const c_void),
        (0x1_4043_6c30, it::announce as *const c_void),
        (0x1_40e2_b950, it::reconsider_combat as *const c_void),
        (0x1_4089_ec60, it::tell_fight as *const c_void),
        (0x1_40f1_fbc0, it::look_away as *const c_void),
        (0x1_40da_dfb0, it::mover as *const c_void),
        (0x1_40e4_5250, it::look_at as *const c_void),
        (0x1_40e8_5150, it::stop_shooting as *const c_void),
        (0x1_40d8_e290, it::take_weapon as *const c_void),
        (0x1_403f_e5f0, it::dress as *const c_void),
        (0x1_40d9_46a0, it::end_conversation as *const c_void),
        (0x1_40d9_6a70, it::leave_furniture as *const c_void),
        (0x1_40e0_eaa0, it::leave_furniture as *const c_void),
        (0x1_40e7_9df0, it::forget_mount as *const c_void),
        (0x1_40e2_a2f0, it::forget_leader as *const c_void),
        (0x1_40e4_5650, it::clear_head_track as *const c_void),
        (0x1_40df_f4d0, it::stop_fighting as *const c_void),
        (0x1_403f_7a40, it::end_scene_action as *const c_void),
        (0x1_40f1_f820, it::stop_way as *const c_void),
        (0x1_40d8_af00, it::obey as *const c_void),
        (0x1_40da_8ed0, it::give_up as *const c_void),
        (0x1_4040_f620, it::distance as *const c_void),
        (0x1_40e2_8af0, it::all_steps as *const c_void),
        (0x1_40da_e8e0, it::no_request as *const c_void),
        (0x1_40cd_b160, it::place_of_number as *const c_void),
        (0x1_40cd_b310, it::number_at_place as *const c_void),
        (0x1_4015_2950, it::add_change as *const c_void),
        (0x1_4011_5740, it::new_number as *const c_void),
        // What does nothing here, or finds nothing.
        (0x1_4015_29b0, it::nothing as *const c_void),
        (0x1_4048_1000, it::nothing as *const c_void),
        (0x1_4071_8f40, it::nothing as *const c_void),
        (0x1_4071_8f50, it::nothing as *const c_void),
        (0x1_4071_8f70, it::nothing as *const c_void),
        (0x1_40d7_ed10, it::nothing as *const c_void),
        (0x1_40d8_9d40, it::nothing as *const c_void),
        (0x1_40d9_04b0, it::nothing as *const c_void),
        (0x1_40da_6f10, it::nothing as *const c_void),
        (0x1_40da_eec0, it::nothing as *const c_void),
        (0x1_40da_f860, it::nothing as *const c_void),
        (0x1_40e3_5510, it::nothing as *const c_void),
        (0x1_40e3_58c0, it::nothing as *const c_void),
        (0x1_40e6_11a0, it::nothing as *const c_void),
        (0x1_40e6_fbc0, it::nothing as *const c_void),
        (0x1_4058_d890, it::nothing as *const c_void),
        (0x1_4089_e260, it::nothing as *const c_void),
        (0x1_4204_2160, it::is_menu_open as *const c_void),
        (0x1_4204_baf0, it::nothing as *const c_void),
        (0x1_40da_eda0, it::nothing as *const c_void),
        (0x1_40cd_9da0, it::nothing as *const c_void),
        (0x1_40cd_e190, it::nothing as *const c_void),
    ];
    let mut game = game();
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for &(address, stand_in) in replaced {
            // SAFETY: the signatures are those of the originals, and all tests of this program want the same. Those that
            // do nothing leave their arguments alone, whatever these are.
            unsafe { game.replace(address, stand_in) };
        }
        call!(game, REGISTER_HANDLES, fn());
        call!(game, REGISTER_CLASSES, fn());
        write(global::SAVING, 0, room(0x40));
        write(global::SAVES, 0, room(0x80));
        write(ACTOR_VALUES, 0x8, (it::actor_value as *const c_void).expose_provenance());
        write(ACTOR_VALUES, 0x48, (it::set_actor_value as *const c_void).expose_provenance());
        let calendar = room(0x40);
        for place in 1..7 {
            write(calendar, place * 8, room(0x10));
        }
        write(global::CALENDAR, 0, calendar);
    });
    game
}

/// The records of the owner's main plugin that matter here, as both sides have them.
struct Records {
    forms: Forms,
    /// The fields of each package, and the version of the editor's format.
    packages: BTreeMap<FormId, (u16, Vec<u8>)>,
}

/// The fields of a record without its scripts, as these only run with the game's machine for them.
fn without_scripts(data: &[u8]) -> Vec<u8> {
    let others = Fields::new(data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
    others.flat_map(|field| [&field.tag.0[..], &(field.data.len() as u16).to_le_bytes(), field.data].concat()).collect()
}

/// Something that is rare in the owner's packages, or rare together.
#[derive(Clone, Copy, PartialEq)]
enum Rarity {
    /// These flags.
    Flags(Flags),
    /// These flags, and a time from any hour on.
    FlagsAtAnyHour(Flags),
    /// Every place and target in the inputs has to do with why the package interrupts others.
    About(Subject),
    /// People play something at the end.
    PlaysEnd,
}

/// Gives a package one of these, for most of them.
fn vary(package: u32, data: &mut Vec<u8>) {
    /// Where the fields have why a package interrupts others, the hour, and how long it takes.
    const INTERRUPT: usize = 5;
    const HOUR: usize = 3;
    const MINUTES: usize = 8;
    /// The kinds of a place and of a target that have to do with an interruption.
    const PLACE: u32 = 10;
    const TARGET: u32 = 5;

    let is_for_fights = Fields::new(data).map(Result::unwrap).any(|field| {
        field.tag == Tag(*b"PKDT")
            && Interruption::from_number(field.data[INTERRUPT] as i8) == Some(Interruption::Combat)
    });
    let rarity = match package % 9 {
        _ if is_for_fights => Rarity::About(Subject::Opponent),
        0 => Rarity::FlagsAtAnyHour(Flags::MUST_COMPLETE),
        1 => Rarity::FlagsAtAnyHour(Flags::MUST_COMPLETE | Flags::IS_FROM_SCRIPT),
        2 => Rarity::Flags(Flags::MUST_REACH_PLACE | Flags::ONCE_PER_DAY),
        3 => Rarity::Flags(Flags::UNLOCKS_DOORS_AT_END),
        4 => Rarity::About(Subject::Opponent),
        5 => Rarity::About(Subject::Destination),
        6 => Rarity::About(Subject::Commanded),
        7 => Rarity::PlaysEnd,
        _ => return,
    };
    let field = |tag: Tag, value: &[u8]| [&tag.0[..], &(value.len() as u16).to_le_bytes(), value].concat();
    let mut is_end = false;
    let varied = Fields::new(data).map(Result::unwrap).flat_map(|old| {
        let mut value = old.data.to_vec();
        let mut put = |offset: usize, number: u32| value[offset..][..4].copy_from_slice(&number.to_le_bytes());
        match (&old.tag.0, rarity) {
            (b"PKDT", Rarity::Flags(flags) | Rarity::FlagsAtAnyHour(flags)) => {
                let old = Flags::from_bits_retain(u32::from_le_bytes(old.data[..4].try_into().unwrap()));
                put(0, (old.difference(Flags::MUST_COMPLETE) | flags).bits());
            }
            (b"PSDT", Rarity::FlagsAtAnyHour(_)) => {
                put(MINUTES, 180);
                value[HOUR] = 0xff;
            }
            (b"PLDT", Rarity::About(subject)) => {
                put(0, PLACE);
                put(4, subject.number());
            }
            (b"PTDA", Rarity::About(subject)) => {
                put(0, TARGET);
                put(4, subject.number());
            }
            (b"INAM", Rarity::PlaysEnd) if is_end => put(0, 1),
            _ => {}
        }
        is_end = old.tag.0 == *b"POEA" || is_end && old.tag.0 != *b"POCA";
        field(old.tag, &value)
    });
    *data = varied.collect();
}

/// Reads them once.
fn records() -> &'static Records {
    const WANTED: [Tag; 4] = [Package::TAG, FormList::TAG, Person::TAG, Quest::TAG];

    fn visit(items: Items<'_>, plugin: &mut BTreeMap<Tag, Vec<u8>>, packages: &mut BTreeMap<FormId, (u16, Vec<u8>)>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if WANTED.contains(&record.tag) => {
                    let mut data = record.data().unwrap().into_owned();
                    if record.tag == Package::TAG {
                        vary(record.id, &mut data);
                    }
                    let head = [data.len() as u32, 0, record.id, 0].map(u32::to_le_bytes).concat();
                    let group = plugin.entry(record.tag).or_default();
                    group.extend([&record.tag.0[..], &head, &record.version.to_le_bytes(), &[0; 2], &data].concat());
                    if record.tag == Package::TAG {
                        packages.insert(FormId(record.id), (record.version, without_scripts(&data)));
                    }
                }
                Item::Group(group) => match group.kind {
                    GroupKind::Type(tag) if !WANTED.contains(&tag) => {}
                    _ => visit(group.items, plugin, packages),
                },
                Item::Record(_) => {}
            }
        }
    }

    static RECORDS: OnceLock<Records> = OnceLock::new();
    RECORDS.get_or_init(|| {
        let contents = fs::read(data::folder().join("Fallout4.esm")).unwrap();
        let (mut groups, mut packages) = (BTreeMap::new(), BTreeMap::new());
        visit(plugin::read(&contents).unwrap().1, &mut groups, &mut packages);
        let header = plugin::read(&contents).unwrap().0;
        let mut smaller = Vec::new();
        smaller.extend(b"TES4");
        smaller.extend([18_u32, 1, 0, 0].map(u32::to_le_bytes).concat());
        smaller.extend([131, 0, 0, 0]);
        smaller.extend([&b"HEDR"[..], &12_u16.to_le_bytes(), &[0; 12]].concat());
        for (tag, records) in groups {
            smaller.extend([&b"GRUP"[..], &(records.len() as u32 + 24).to_le_bytes(), &tag.0, &[0; 12]].concat());
            smaller.extend(records);
        }
        let plugin = Plugin { name: "Fallout4.esm".to_owned(), header, slot: Slot::Normal(0), masters: Vec::new() };
        let mut forms = Forms::default();
        forms.load(&plugin, &smaller, None).unwrap();
        Records { forms, packages }
    })
}

/// What the game has of these records. It makes each package when somebody first has it in a list.
struct Theirs<'g> {
    game: &'g Game,
    records: &'static Records,
}

/// Makes a form of the game without its list of all forms, in which it would look for a free number.
fn alone<R>(make: impl FnOnce() -> R) -> R {
    let handler: Object = read(global::DATA_HANDLER, 0);
    write(global::DATA_HANDLER, 0, 0_usize);
    let made = make();
    write(global::DATA_HANDLER, 0, handler);
    made
}

const IS_PERSISTENT: u16 = 1 << 6;

impl Theirs<'_> {
    fn package(&self, id: FormId) -> Object {
        if let Some(package) = KNOWN.with_borrow(|known| known.get(&id.0).copied()) {
            return package;
        }
        const END_ANIMATION: usize = 0x90;

        let Some((version, data)) = self.records.packages.get(&id) else { return 0 };
        let package = alone(|| self.game.load_form(Package::TAG, *version, data).address);
        self.know(package, id);
        // Links are numbers until all forms are there: the quest, the animations, and with the steps the template.
        for offset in [0x48, 0x68, 0x70, 0x78, 0x90, 0xa8] {
            write(package, offset, 0_usize);
        }
        let record = &self.records.forms.packages.get(id).unwrap().data;
        if record.end.animation.is_some() {
            write(package, END_ANIMATION, room(0x20));
        }
        let steps: Object = read(package, 0x30);
        write(steps, 0x30, record.based_on.map_or(0, |template| self.package(template.id)));
        write(package, ACTION, Action::Custom.number());
        package
    }

    fn know(&self, form: Object, id: FormId) {
        write(form, 0x14, id.0);
        KNOWN.with_borrow_mut(|known| known.insert(id.0, form));
    }

    /// A list of forms, of which the packages are there.
    fn list(&self, list: Option<Link<FormList>>) -> Object {
        let Some(list) = list.and_then(|list| self.records.forms.get(list)) else { return 0 };
        let packages = list.data.forms.iter().flatten().filter(|link| self.records.packages.contains_key(&link.id));
        let form = alone(|| self.game.create_form(FormList::TAG).unwrap().address);
        self.array(form + 0x20, packages.map(|link| self.package(link.id)).collect());
        form
    }

    /// Fills a `BSTArray`.
    fn array(&self, array: Object, items: Vec<Object>) {
        let count = items.len() as u32;
        write(array, 0, items.leak().as_ptr().expose_provenance());
        write(array, 8, count);
        write(array, 0x10, count);
    }

    /// The record of a person with nothing but their packages.
    fn person(&self, person: &Person) -> Object {
        const PACKAGES: usize = 0xf8 + 0x18;
        let form = alone(|| self.game.create_form(Person::TAG).unwrap().address);
        let list = form + PACKAGES;
        let own = rules::everyday(&self.records.forms, &person.packages).map(|package| self.package(package.id));
        let mut node = list;
        for (index, package) in own.enumerate() {
            if index > 0 {
                let next = room(2);
                write(node, 8, next);
                node = next;
            }
            write(node, 0, package);
        }
        let special = &person.special_packages;
        write(form, 0x2c0, self.list(special.default.map(|list| Link::new(list.id))));
        let overrides = form + OVERRIDES;
        self.overrides(overrides, special);
        form
    }

    fn overrides(&self, collection: Object, special: &SpecialPackages) {
        let lists = [
            special.spectator,
            special.sees_body,
            special.guard_warns,
            special.enters_combat,
            special.follower_order,
            special.elevator,
        ];
        for (offset, list) in (8..).step_by(8).zip(lists) {
            write(collection, offset, self.list(list));
        }
    }

    /// Lets an actor stand for aliases.
    fn aliases(&self, actor: Object, aliases: &[&AliasGifts]) {
        const ADD_EXTRA: usize = 0x1_4004_2fa0;
        const CREATE: usize = 0x1_400b_f040;
        /// The tables of the packages of aliases, and of those that replace others.
        const TABLES: [usize; 2] = [0x1_4371_4220, 0x1_4371_42b0];
        /// Where a table has how many places there are, its end, and its places.
        const PLACES: usize = 0xc;
        const END: usize = 0x18;
        const FIRST: usize = 0x28;

        let extra = call!(self.game, CREATE, fn(Object) -> Object, room(7));
        let mut next = TABLES.map(|table| read::<Object>(table, END));
        let mut instances = Vec::new();
        for gifts in aliases {
            let (alias, packages, collection) = (room(1), room(3), room(7));
            let given = gifts.packages.iter().flatten().map(|link| self.package(link.id)).filter(|&it| it != 0);
            self.array(packages, given.collect());
            self.overrides(collection, &gifts.special_packages);
            instances.extend([0, alias, packages]);
            for (next, value) in next.iter_mut().zip([packages, collection]) {
                let entry = room(3);
                write(entry, 0, [alias, value, *next]);
                *next = entry;
            }
        }
        let count = instances.len() as u32 / 3;
        if count > 0 {
            for (table, first) in TABLES.into_iter().zip(next) {
                write(table, PLACES, 1_u32);
                write(table, FIRST, first);
            }
            self.array(extra + 0x18, instances);
            write(extra, 0x20, count);
            write(extra, 0x28, count);
            call!(self.game, ADD_EXTRA, fn(Object, Object) -> Object, read(actor, field::EXTRA), extra);
        }
    }
}

/// Where a package has the number of what people do for it.
const ACTION: usize = 0xc0;
/// Where a person has the lists for special moments.
const OVERRIDES: usize = 0x1c0;

/// The numbers of references, which is all that a save wants to know of the world here.
struct Numbers<'a>(&'a References);

impl places::Surroundings for Numbers<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.0.key(id)
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.0.get(reference).map(Reference::id)
    }
    fn presence(&self, _: ReferenceKey) -> Option<Presence> {
        None
    }
    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        unreachable!()
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        unreachable!()
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn space(&self, _: Link<Cell>) -> Option<Space> {
        unreachable!()
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        unreachable!()
    }
    fn land(&self, _: Link<World>) -> Link<World> {
        unreachable!()
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        unreachable!()
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        unreachable!()
    }
}

/// What is kept of steps here is only a number, which has no place in saves: how steps are saved has tests of its own.
struct NoSteps<'a>(Option<&'a Chosen>);

impl Keeper for NoSteps<'_> {
    type State = u32;

    fn kind(&self, _: &u32) -> Remembered {
        unreachable!()
    }
    fn save(&self, _: &u32, _: &mut Writer<'_>) {
        unreachable!()
    }
    fn load(&self, _: Remembered, _: &mut Reader<'_>) -> f4_formats::Result<u32> {
        unreachable!()
    }
}

/// Packages are only made here and remember nothing of their own yet, so nobody has to answer for it.
impl Archive for NoSteps<'_> {
    fn crime_place(&self, _: CrimeMark) -> Option<u16> {
        unreachable!()
    }
    fn crime_at(&self, _: i8, _: u16) -> Option<CrimeMark> {
        unreachable!()
    }
    fn shared_package(&self, id: FormId) -> Option<Arc<MadePackage>> {
        let Some(Chosen::Made(made)) = self.0 else { return None };
        (made.id == id).then(|| Arc::clone(made))
    }
    fn milliseconds(&self) -> u64 {
        0
    }
}

/// Lets the game write something into a save. Before, the list of numbers is empty.
fn written(action: impl FnOnce(Object)) -> Vec<u8> {
    const SIZE: usize = 0x1_0000;
    extern "win64" fn form(buffer: Object) -> Object {
        read(buffer, 0x28)
    }
    thread_local!(static CLASS: Object = {
        let class = room(0x10);
        write(class, 8, (form as *const c_void).expose_provenance());
        write(class, 0x18, (stand_ins::nothing as *const c_void).expose_provenance());
        class
    });
    SAVED.take();
    let (mut data, buffer) = (vec![0_u8; SIZE], [0_u64; 10]);
    let buffer = (&raw const buffer).expose_provenance();
    write(buffer, 0, CLASS.with(|&class| class));
    write(buffer, 8, data.as_mut_ptr().expose_provenance());
    write(buffer, 0x10, SIZE as u32);
    action(buffer);
    data.truncate(read::<u32>(buffer, 0x14) as usize);
    data
}

impl Both<'_> {
    /// Checks that they do something in this frame, or that they do not.
    fn goes_on(&self) {
        const CAN_GO_ON: usize = 0x1_40e2_cc80;
        const RUNNING: usize = 0x1_40e2_a710;
        let package = call!(self.game, RUNNING, fn(Object) -> Object, self.process);
        let running = self.errands.running().map(|errand| errand.package.id()).unwrap_or_default();
        assert_eq!(running, id_of(package));
        if package != 0 {
            let (process, actor) = (self.process, self.actor());
            let theirs = call!(self.game, CAN_GO_ON, fn(Object, Object, Object) -> bool, process, actor, package);
            assert_eq!(self.errands.goes_on(facts().is_menu_open, &self.world()), theirs, "{running} {:?}", facts());
        }
    }

    /// Checks that the packages that somebody has are the same in a save, and that both read them again. Returns how
    /// many these were.
    fn save(&self) -> u32 {
        const SAVE: usize = 0x1_40e2_1c20;
        const LOAD: usize = 0x1_40e2_1e90;
        const MAKE_ERRAND: usize = 0x1_40e2_1720;
        const POSITION: usize = 0x24;

        let world = Numbers(&self.references);
        let forms = &self.theirs.records.forms;
        let pairs = [
            (&self.errands.current, self.process + field::CURRENT),
            (&self.errands.interruption, self.near + field::INTERRUPTION),
        ];
        let mut count = 0;
        for (ours, theirs) in pairs {
            let has_begun = |errand: &Errand<u32>| errand.doing.as_ref().is_some_and(|doing| doing.progress.is_some());
            // What was said already is not here yet. And the game crashes if an older package has what was kept of another
            // one.
            let keeps_more = |errand: &Errand<u32>| {
                let kind = Kind::from_number(errand.package.package(forms).unwrap().kind).unwrap();
                kind.keeps_more() || kind != Kind::Custom && errand.doing.is_some()
            };
            if ours.as_ref().is_some_and(|errand| has_begun(errand) || keeps_more(errand)) {
                continue;
            }
            let steps = NoSteps(ours.as_ref().map(|errand| &errand.package));
            let bytes = written(|buffer| call!(self.game, SAVE, fn(Object, Object), theirs, buffer));
            let their_numbers: Vec<_> = SAVED.with_borrow(|saved| saved.iter().copied().map(FormId).collect());
            let save = |errand: Option<&Errand<u32>>| {
                let mut numbers = FormNumbers::default();
                let mut writer = Writer::new(&mut numbers);
                Errand::save(errand, forms, &steps, &world, &mut writer);
                (writer.finish(), numbers)
            };
            let (our_bytes, numbers) = save(ours.as_ref());
            assert_eq!(our_bytes, bytes, "{ours:?}");
            assert_eq!(numbers.numbers(), their_numbers);

            let mut reader = Reader::new(&bytes, &numbers, 68);
            let again = Errand::load(forms, &steps, &world, &mut reader).unwrap();
            reader.finish().unwrap();
            assert_eq!(again.is_some(), ours.is_some());
            assert_eq!(save(again.as_ref()).0, bytes, "{ours:?}");

            let load = |bytes: &[u8]| {
                let (loaded, buffer) = (room(6), [0_u64; 10]);
                call!(self.game, MAKE_ERRAND, fn(Object) -> Object, loaded);
                let buffer = (&raw const buffer).expose_provenance();
                write(buffer, 8, bytes.as_ptr().expose_provenance());
                write(buffer, 0x20, bytes.len() as u32);
                call!(self.game, LOAD, fn(Object, Object), loaded, buffer);
                assert_eq!(read::<u32>(buffer, POSITION) as usize, bytes.len(), "the game reads another length");
                loaded
            };
            let is_shared = |errand: &Errand<u32>| {
                errand.package.package(forms).is_some_and(|package| package.kind == Kind::Trespass.number())
            };
            if ours.as_ref().is_some_and(is_shared) {
                // The game finds it later, with the trespasser.
                count += 1;
                continue;
            }
            let loaded = load(&bytes);
            if let Some(ours) = ours {
                // One that the game makes again has another number.
                write(read(loaded, 8), 0x14, ours.package.id().0);
                count += 1;
            }
            let their_bytes = written(|buffer| call!(self.game, SAVE, fn(Object, Object), loaded, buffer));
            assert_eq!(their_bytes, bytes, "{ours:?}");

            // From before the package had another version.
            if matches!(ours, Some(Errand { package: Chosen::Record(_), .. })) {
                const VERSION: std::ops::Range<usize> = 4..8;
                let mut old = bytes.clone();
                old[VERSION].fill(0);
                let loaded = load(&old);
                let their_bytes = written(|buffer| call!(self.game, SAVE, fn(Object, Object), loaded, buffer));
                let mut reader = Reader::new(&old, &numbers, 68);
                let again = Errand::load(forms, &steps, &world, &mut reader).unwrap();
                // The numbers of forms can have other places now.
                assert_eq!(save(again.as_ref()).0, their_bytes, "{ours:?}");
            }
        }
        count
    }
}

/// Somebody in both worlds, and how far they are.
struct Both<'g> {
    game: &'g Game,
    theirs: Theirs<'g>,
    references: References,
    /// Everybody and everything that a package can be about, the person first.
    things: Vec<(FormId, ReferenceKey, Object)>,
    /// The process of the person, and its parts for those whom the game looks at closely.
    process: Object,
    near: Object,
    nearest: Object,
    aliases: Vec<&'static AliasGifts>,
    record: &'static Person,
    errands: Errands<u32>,
    /// The next number of a package that the game makes, and of what is kept of a step.
    next: u32,
}

/// What people are about in the tests, by the numbers of the references.
const THINGS: [u32; 4] = [0x1000, 0x1001, 0x1002, 0x1003];
const ROOM: FormId = FormId(0x1100);

impl<'g> Both<'g> {
    fn new(game: &'g Game, record: &'static Person, aliases: Vec<&'static AliasGifts>, closeness: Closeness) -> Self {
        const MAKE_PROCESS: usize = 0x1_40e2_8120;
        const MAKE_ERRAND: usize = 0x1_40e2_1720;
        /// What gives the object with what the game uses by default, and where that has the list of packages.
        const DEFAULT_OBJECTS: usize = 0x1_4006_b2a0;
        const DEFAULT_PACKAGES: usize = 0xf0;

        // Nobody has a model before they are there, or a player to be compared with.
        FACTS.set(None);
        write(global::PLAYER, 0, 0_usize);
        write(global::PLAYER_REFERENCE, 0, 0_usize);
        let theirs = Theirs { game, records: records() };
        let mut references = References::default();
        let things: Vec<_> = THINGS
            .iter()
            .map(|&id| {
                let is_actor = id % 2 == 0;
                let tag = if is_actor { PlacedPerson::TAG } else { PlacedObject::TAG };
                let id = FormId(id);
                let object = alone(|| game.create_form(tag).unwrap().address);
                theirs.know(object, id);
                write(object, 0x10, 1_u32 << 3);
                write(object, 0x18, read::<u16>(object, 0x18) | IS_PERSISTENT);
                let mut handle = 0_u32;
                call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, object, &mut handle);
                assert_ne!(handle, 0);
                let ours = if is_actor { Reference::actor(id) } else { Reference::object(id) };
                (id, references.add(ours).unwrap(), object)
            })
            .collect();

        let actor = things[0].2;
        let (process, near, nearest) = (room(0x1d), room(0x98), room(0xb4));
        call!(game, MAKE_PROCESS, fn(Object) -> Object, process);
        call!(game, MAKE_ERRAND, fn(Object) -> Object, near + field::INTERRUPTION);
        let parts = match closeness {
            Closeness::High => [room(1), near, nearest],
            Closeness::MiddleHigh => [room(1), near, 0],
            Closeness::MiddleLow => [room(1), 0, 0],
            Closeness::Low => [0; 3],
        };
        write(process, 0, parts);
        if parts[0] != 0 {
            write(parts[0], 0, -1);
        }
        write(process, field::LEVEL, closeness as u8);
        write(actor, field::PROCESS, process);
        write(actor, field::BASE, theirs.person(record));
        let cell = alone(|| game.create_form(Cell::TAG).unwrap().address);
        theirs.know(cell, ROOM);
        write(cell, 0x40, 1_u16);
        write(actor, field::CELL, cell);
        theirs.aliases(actor, &aliases);
        let defaults = alone(|| call!(game, DEFAULT_OBJECTS, fn() -> Object));
        write(defaults, DEFAULT_PACKAGES, theirs.list(Some(default_list())));

        // The player is only there to be asked.
        let player = room(0x200);
        write(player, field::EXTRA, read::<Object>(actor, field::EXTRA));
        write(global::PLAYER, 0, player);
        write(global::PLAYER_REFERENCE, 0, player);
        Self {
            game,
            theirs,
            references,
            things,
            process,
            near,
            nearest,
            aliases,
            record,
            errands: Errands::default(),
            next: 0,
        }
    }

    fn actor(&self) -> Object {
        self.things[0].2
    }

    /// Makes something so in both worlds.
    fn set(&self, facts: Facts) {
        // The game's forms get another one each time that it makes some.
        thread_local!(static DATA_HANDLER: Object = room(0x300));
        write(global::DATA_HANDLER, 0, DATA_HANDLER.with(|&handler| handler));
        let actor = self.actor();
        let calendar: Object = read(global::CALENDAR, 0);
        let weekday = Weekday::ALL.iter().position(|&day| day == facts.now.weekday).unwrap();
        let values = [77.0, facts.now.month.into(), facts.now.day.into(), facts.now.hour, (weekday + 7) as f32];
        for (place, value) in (1..).zip(values) {
            write(read(calendar, place * 8), 0x30, value);
        }
        write(global::FRAME_SECONDS, 0, facts.seconds);
        let fight = room(0x80);
        write(fight, 0x18c, facts.is_fight_over);
        write(actor, field::FIGHT, if facts.has_fight { fight } else { 0 });
        let opponent = self.thing(facts.opponent).map_or(0, |thing| handle(self.game, thing));
        write(actor, field::OPPONENT, opponent);
        write(self.process, field::IGNORES_FIGHTS, facts.ignores_fights);
        let race = room(0x100);
        write(race, 0x1a0, u32::from(facts.is_immobile) << 9);
        write(actor, field::RACE, race);
        let flags: u32 = read(actor, field::SCENE_FLAGS);
        write(actor, field::SCENE_FLAGS, flags & !(1 << 7) | u32::from(facts.takes_commands) << 7);
        write(actor, field::POSITION, facts.position);
        write(actor, field::ANGLE + 8, facts.position[0]);
        let player: Object = read(global::PLAYER, 0);
        let cell: Object = read(actor, field::CELL);
        write(player, field::CELL, if facts.is_with_player { cell } else { 0 });
        // Actors have the table of functions for their fights themselves.
        write(player, 0, read::<Object>(actor, 0));
        write(player, field::FIGHT, if facts.is_player_in_fight { room(0x80) } else { 0 });
        FACTS.set(Some(facts));
    }

    fn thing(&self, id: FormId) -> Option<Object> {
        self.things.iter().find(|thing| thing.0 == id).map(|thing| thing.2)
    }

    fn id_of_key(&self, key: Option<ReferenceKey>) -> FormId {
        key.and_then(|key| self.references.get(key)).map(Reference::id).unwrap_or_default()
    }

    fn id_of_handle(&self, handle_of_one: u32) -> FormId {
        let found = self.things.iter().find(|thing| handle(self.game, thing.2) == handle_of_one);
        found.map_or(FormId(0), |thing| thing.0)
    }

    fn world(&self) -> Ours<'_> {
        Ours {
            forms: &self.theirs.records.forms,
            aliases: &self.aliases,
            record: self.record,
            references: &self.references,
            things: &self.things,
            lines: Vec::new(),
        }
    }

    /// Lets both do the same, and checks that both want the same and are as far afterwards.
    fn both(&mut self, what: &str, ours: impl FnOnce(&mut Errands<u32>, &mut Ours<'_>), theirs: impl FnOnce(&Self)) {
        LINES.take();
        theirs(self);
        let their_lines = plain(LINES.take());
        let mut errands = std::mem::take(&mut self.errands);
        let mut world = self.world();
        ours(&mut errands, &mut world);
        let lines = plain(std::mem::take(&mut world.lines));
        self.errands = errands;
        assert_eq!(lines, their_lines, "{what}: {:?}", facts());
        assert_eq!(self.our_state(), self.their_state(), "{what}: {:?}", facts());
    }
}

/// What a request is among the lines. Some nobody can see in the game here.
fn line(request: &Request<u32>) -> Option<Line> {
    Some(match request {
        Request::Announce(package, moment) => Line::Announce(package.id(), *moment),
        Request::Stop(errand) => {
            let progress = errand.doing.as_ref().and_then(|doing| doing.progress.as_ref())?;
            let Progress::Procedure(number) = progress else { unreachable!() };
            Line::Stop(*number)
        }
        Request::ForgetDoings if facts().closeness.is_near() => Line::ForgetDoings,
        Request::ForgetLeader => Line::ForgetLeader,
        Request::UnlockDoors => Line::UnlockDoors,
        Request::ReconsiderCombat(_) => Line::ReconsiderCombat,
        Request::TellFight => Line::TellFight,
        Request::LookAway => Line::LookAway,
        Request::LookAtPlayer => Line::LookAtPlayer,
        Request::StopShooting => Line::StopShooting,
        Request::TakeWeapon => Line::TakeWeapon,
        Request::Dress { with_weapon } => Line::Dress(*with_weapon),
        Request::EndConversation => Line::EndConversation,
        Request::LeaveFurniture => Line::LeaveFurniture,
        Request::ForgetMount => Line::ForgetMount,
        Request::StopFighting => Line::StopFighting,
        Request::EndSceneAction => Line::EndSceneAction,
        Request::WaitForPlayer(waits) => Line::WaitForPlayer(*waits),
        Request::StopWay => Line::StopWay,
        Request::Obey => Line::Obey,
        Request::GiveUpCommand => Line::GiveUpCommand,
        Request::ForgetDoings
        | Request::LeaveLeader
        | Request::StopSprinting
        | Request::CalmDown
        | Request::ReportTheft
        | Request::TellScene
        | Request::FreePlayer => return None,
    })
}

/// The lines without what changes nothing if it is done twice in a row: the game does so for doors. It also looks away
/// whenever it forgets the doings of somebody who does not fight.
fn plain(lines: Vec<Line>) -> Vec<Line> {
    let mut lines: Vec<_> = lines.into_iter().filter(|line| *line != Line::LookAway).collect();
    lines.dedup_by(|one, other| one == other && matches!(one, Line::UnlockDoors));
    lines
}

fn handle(game: &Game, reference: Object) -> u32 {
    let mut handle = 0_u32;
    call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, reference, &mut handle);
    handle
}

/// One package as far as both sides can be compared: its number, step, the bits of its hour, its flags, its target, and
/// whether something is kept of steps.
type PlainErrand = Option<(FormId, u32, u32, u32, FormId, bool)>;

/// How far somebody is, as far as both sides can be compared.
#[derive(Debug, PartialEq)]
struct State {
    current: PlainErrand,
    interruption: PlainErrand,
    /// The package, step, target and marks.
    before: Option<(FormId, u32, FormId, u8)>,
    target: FormId,
    marks: u8,
    done_today: BTreeSet<(FormId, u8)>,
    start: Option<[u32; 4]>,
    goes_on: bool,
    plays_end: bool,
    has_scene_package: bool,
    is_mounting: bool,
    timers: [u32; 2],
    checked_hour: Option<i32>,
    asked: Option<Asked>,
    /// The number, the package, whether they listen, whether they are in the workshop, and how long they stay.
    command: (u32, FormId, bool, bool, u32),
}

const ALL_MARKS: u8 = Marks::all().bits();

impl Both<'_> {
    fn our_state(&self) -> State {
        let Errands { current, interruption, before, target, marks, command, start, .. } = &self.errands;
        let is_high = facts().closeness == Closeness::High;
        let errand = |errand: &Option<Errand<u32>>| {
            let errand = errand.as_ref()?;
            let flags = errand.manner.flags.bits();
            Some((
                errand.package.id(),
                errand.step,
                errand.since.to_bits(),
                flags,
                self.id_of_key(errand.target),
                errand.doing.is_some(),
            ))
        };
        let before = before.as_ref().map(|Before { package, step, target, marks }| {
            (package.id(), *step, self.id_of_key(*target), marks.bits())
        });
        let waits = command.package.as_ref().map(Chosen::id).unwrap_or_default();
        State {
            current: errand(current),
            interruption: errand(interruption),
            before,
            target: self.id_of_key(*target),
            marks: marks.bits(),
            done_today: self.errands.done_today.iter().collect(),
            start: start.map(|spot| {
                let Vec3 { x, y, z } = spot.position;
                [x, y, z, spot.heading].map(f32::to_bits)
            }),
            goes_on: self.errands.goes_on_for_player && is_high,
            plays_end: self.errands.plays_end,
            has_scene_package: self.errands.has_scene_package,
            is_mounting: self.errands.is_mounting,
            timers: if is_high { [self.errands.until_check, self.errands.until_step] } else { [0.0; 2] }
                .map(f32::to_bits),
            checked_hour: self.errands.checked_hour,
            asked: self.errands.asked(),
            command: (
                command.kind.map_or(0, CommandKind::number),
                waits,
                command.mode.is_some(),
                command.mode == Some(CommandMode::Workshop),
                command.stays_for.to_bits(),
            ),
        }
    }

    fn their_state(&self) -> State {
        const KIND_OF_PACKAGE: u8 = 0x19;
        const KIND_OF_START: u8 = 0x18;
        const KIND_OF_DONE: u8 = 0x1b;
        let (actor, process) = (self.actor(), self.process);
        let closeness = facts().closeness;
        let extra =
            |kind: u8| call!(self.game, 0x1_4004_36a0, fn(Object, u8) -> Object, read(actor, field::EXTRA), kind);
        let errand = |errand: Object| {
            let package: Object = read(errand, 8);
            (package != 0).then(|| {
                let target = self.id_of_handle(read(errand, 0x18));
                let kept: Object = read(errand, 0x10);
                // Packages of some older kinds have something else there.
                let kind = |kept| call!(self.game, read(read(kept, 0), 8), fn(Object) -> i32, kept);
                let has_steps = kept != 0 && kind(kept) == i32::from(Kind::Custom.number());
                (id_of(package), read(errand, 0x1c), read(errand, 0x20), read(errand, 0x24), target, has_steps)
            })
        };
        let before = extra(KIND_OF_PACKAGE);
        let before = (before != 0).then(|| {
            let [is_step_done, has_used, is_ended] = read::<[bool; 3]>(before, 0x28).map(u8::from);
            let target = self.id_of_handle(read(before, 0x24));
            (id_of(read(before, 0x18)), read(before, 0x20), target, has_used | is_step_done << 1 | is_ended << 5)
        });
        let start = extra(KIND_OF_START);
        let mut done_today = BTreeSet::new();
        let done = extra(KIND_OF_DONE);
        let mut node: Object = if done == 0 { 0 } else { read(done, 0x18) };
        while node != 0 {
            let item: Object = read(node, 0);
            if item != 0 {
                done_today.insert((id_of(read(item, 0)), read(item, 8)));
            }
            node = read(node, 8);
        }
        let hours: Object = read(process, 0);
        let flags: u32 = read(actor, field::SCENE_FLAGS);
        let asked: u32 = read(actor, field::ASKED);
        let is_high = closeness == Closeness::High;
        let (near, nearest) = (self.near, self.nearest);
        State {
            current: errand(process + field::CURRENT),
            interruption: if closeness.is_near() { errand(near + field::INTERRUPTION) } else { None },
            before,
            target: self.id_of_handle(read(process, field::TARGET)),
            marks: read::<u8>(process, field::MARKS) & ALL_MARKS,
            done_today,
            start: (start != 0).then(|| read(start, 0x20)),
            goes_on: read::<u8>(nearest, field::GOES_ON) != 0,
            plays_end: read::<u8>(near, field::PLAYS_END) != 0,
            has_scene_package: flags & 1 != 0,
            is_mounting: flags & 1 << 3 != 0,
            timers: if is_high {
                [field::UNTIL_CHECK, field::UNTIL_STEP].map(|offset| read(nearest, offset))
            } else {
                [0; 2]
            },
            checked_hour: (hours != 0).then(|| read::<i32>(hours, 0)).filter(|&hour| hour >= 0),
            asked: (asked & 1 << 16 != 0).then_some(if asked & 1 << 17 != 0 {
                Asked::ToBeginAnew
            } else {
                Asked::ToLook
            }),
            command: (
                read(nearest, field::COMMAND),
                id_of(read(nearest, field::COMMAND_PACKAGE)),
                read::<u8>(nearest, field::LISTENS) != 0 || read::<u8>(nearest, field::IS_IN_WORKSHOP) != 0,
                read::<u8>(nearest, field::IS_IN_WORKSHOP) != 0,
                read(nearest, field::STAYS_FOR),
            ),
        }
    }
}

/// What our side asks.
struct Ours<'a> {
    forms: &'a Forms,
    aliases: &'a [&'static AliasGifts],
    record: &'a Person,
    references: &'a References,
    things: &'a [(FormId, ReferenceKey, Object)],
    lines: Vec<Line>,
}

impl Ours<'_> {
    fn choose(&self, occasion: Option<Occasion>, done_today: &DoneToday) -> Option<Link<Package>> {
        let candidates =
            Candidates { forms: self.forms, aliases: self.aliases, person: self.record, default: Some(default_list()) };
        let can_run = |package: &Form<Package>| {
            let record = &package.data;
            let template = record.based_on.and_then(|template| self.forms.get(template));
            let was_done_today = done_today.contains(package.id);
            let circumstances = Circumstances { now: facts().now, was_done_today, lacks_link: false };
            let hold = |conditions: &Conditions| {
                let is_own = std::ptr::eq(conditions, &raw const record.conditions);
                holds(if is_own { package.id } else { template.unwrap().id })
            };
            rules::can_run(record, template.map(|template| &template.data), &circumstances, hold)
        };
        let package = match occasion {
            None => candidates.everyday(can_run),
            Some(occasion) => candidates.special(occasion, can_run),
        };
        package.map(|package| Link::new(package.id))
    }
}

impl Surroundings for Ours<'_> {
    type State = u32;

    fn forms(&self) -> &Forms {
        self.forms
    }
    fn now(&self) -> schedule::Moment {
        facts().now
    }
    fn timing(&self) -> Timing {
        Timing { seconds: facts().seconds, check_interval: 15.0, step_interval: 3.0 }
    }
    fn closeness(&self) -> Closeness {
        facts().closeness
    }
    fn posture(&self) -> Posture {
        facts().posture
    }
    fn has_model(&self) -> bool {
        facts().has_model
    }
    fn has_no_packages(&self) -> bool {
        false
    }
    fn waits_for_player(&self) -> bool {
        facts().waits
    }
    fn is_in_scene(&self) -> bool {
        facts().is_in_scene
    }
    fn is_moving(&self) -> bool {
        facts().is_moving
    }
    fn is_with_player(&self) -> bool {
        facts().is_with_player
    }
    fn has_fight(&self) -> bool {
        facts().has_fight
    }
    fn is_player_in_fight(&self) -> bool {
        facts().is_player_in_fight
    }
    fn is_in_fight(&self) -> bool {
        facts().has_fight && !facts().is_fight_over
    }
    fn ignores_fights(&self) -> bool {
        facts().ignores_fights
    }
    fn opponent(&self) -> Option<FormId> {
        (facts().opponent != FormId(0)).then_some(facts().opponent)
    }
    fn is_immobile(&self) -> bool {
        facts().is_immobile
    }
    fn takes_commands(&self) -> bool {
        facts().takes_commands
    }
    fn spot(&self) -> Spot {
        let position = facts().position;
        Spot { position: position.into(), heading: position[0], space: Some(Space::Room(Link::new(ROOM))) }
    }
    fn everyday_package(&mut self, done_today: &DoneToday) -> Option<Link<Package>> {
        self.choose(None, done_today)
    }
    fn special_package(&mut self, occasion: Occasion, done_today: &DoneToday) -> Option<Link<Package>> {
        self.choose(Some(occasion), done_today)
    }
    fn target_of(&self, package: &Chosen) -> Option<ReferenceKey> {
        let Chosen::Made(made) = package else { return None };
        let Content::Older(older) = &made.content else { return None };
        match older.target?.who {
            TargetChoice::Reference(Some(link)) => self.references.key(link.id),
            TargetChoice::Myself => Some(self.things[0].1),
            _ => None,
        }
    }
    fn is_at_command_goal(&self) -> bool {
        facts().is_at_goal
    }
    fn request(&mut self, request: Request<u32>) {
        self.lines.extend(line(&request));
    }
}

/// Any facts for somebody at some time.
fn any_facts(random: &mut Random, now: schedule::Moment, closeness: Closeness, has_target: bool) -> Facts {
    let mut one_in = |count: u32| random.below(count) == 0;
    let [waits, is_in_scene, has_fight, is_fight_over, ignores_fights] =
        [one_in(25), one_in(12), one_in(4), one_in(4), one_in(4)];
    let posture = match (one_in(6), one_in(6), one_in(10)) {
        (true, _, _) => Posture::Sits,
        (_, true, _) => Posture::Sleeps,
        (_, _, true) => Posture::Changes,
        _ => Posture::Free,
    };
    Facts {
        posture,
        waits,
        is_in_scene,
        has_fight,
        is_fight_over,
        ignores_fights,
        has_model: !one_in(5),
        is_moving: one_in(2),
        is_with_player: one_in(2),
        is_immobile: one_in(6),
        takes_commands: one_in(2),
        is_at_goal: one_in(2) && has_target,
        is_player_in_fight: one_in(3),
        is_menu_open: one_in(2),
        opponent: FormId(if has_fight { THINGS[2] } else { 0 }),
        // Conditions stay the same for a while, or people would change all the time.
        seed: now.hour as u32 / 3 + u32::from(now.day) * 31,
        now,
        closeness,
        position: [random.between(-900.0, 900.0), random.between(-900.0, 900.0), 12.0],
        seconds: random.between(0.0, 4.0),
    }
}

/// Packages that the game makes for people, by their kinds.
const MADE: [Kind; 19] = [
    Kind::Travel,
    Kind::Wander,
    Kind::Sleep,
    Kind::Eat,
    Kind::Sandbox,
    Kind::Alarm,
    Kind::Flee,
    Kind::Trespass,
    Kind::Spectator,
    Kind::GetUp,
    Kind::DoNothing,
    Kind::InGameDialogue,
    Kind::AvoidReference,
    Kind::BumpReaction,
    Kind::MovementBlocked,
    Kind::VampireFeed,
    Kind::Land,
    Kind::Dismount,
    Kind::Custom,
];

impl Both<'_> {
    /// Makes a package on both sides.
    fn make(&mut self, random: &mut Random) -> (MadePackage, Object) {
        const CREATE: usize = 0x1_4071_7660;
        /// Where a package has its flags, its place, its target, and how many use it.
        const FLAGS: usize = 0x20;
        const PLACE: usize = 0x38;
        const TARGET: usize = 0x40;
        const USERS: usize = 0xc4;
        /// Where it has the hour and the minute when it begins, and how long it takes.
        const SCHEDULE: usize = 0x50;

        let kind = MADE[random.below(MADE.len() as u32) as usize];
        let id = FormId(0xff00_0800 + self.next);
        self.next += 1;
        let theirs = alone(|| call!(self.game, CREATE, fn(i32) -> Object, kind.number().into()));
        self.theirs.know(theirs, id);
        // So that the game does not free it, which it only does with its own list of all forms.
        write(theirs, USERS, 1_u32);
        let flags = [0, 4, 4, 4, 2, 0x404, 0x40, 0x80, 0x400, 0x4000, 0x10_0000][random.below(11) as usize];
        let mut made = if kind == Kind::Custom {
            // The steps have tests of their own, and do not matter here.
            let mut made = wait_for_dialogue();
            made.inputs = Inputs::default();
            let mut made = MadePackage::with_steps(id, Action::KeepAnEyeOn, made);
            made.package.flags = flags;
            made
        } else {
            let mut older = Older::new(kind).unwrap();
            older.flags |= Flags::from_bits_retain(flags);
            if let Some(target) = &mut older.target {
                let thing = THINGS[random.below(4) as usize];
                target.who = [
                    TargetChoice::Reference(Some(Link::new(FormId(thing)))),
                    TargetChoice::Myself,
                    TargetChoice::Alias(3),
                ][random.below(3) as usize];
                write_target(self, read(theirs, TARGET), target);
            }
            if let Some(place) = &mut older.place
                && random.below(2) == 0
            {
                place.at = PlaceChoice::Here;
                write(read(theirs, PLACE), 8, 2_u8);
            }
            let action = kind.action(&Parts::default()).unwrap_or(Action::Travel);
            MadePackage::older(id, older, action)
        };
        if random.below(2) == 0 {
            let hour = random.integer_between(-1, 23) as i8;
            let minute = if random.below(3) == 0 { 30 } else { 0 };
            let minutes = [0, 30, 120, 600][random.below(4) as usize];
            made.package.schedule = Schedule { hour, minute, minutes, ..made.package.schedule };
            write(theirs, SCHEDULE + 3, [hour, minute]);
            write(theirs, SCHEDULE + 8, minutes);
        }
        write(theirs, FLAGS, made.package.flags);
        write(theirs, ACTION, made.action.number());
        (made, theirs)
    }

    /// Lets something be kept of the steps of what the person does now.
    fn begin_steps(&mut self) {
        let errand = match facts().closeness.is_near() && self.errands.interruption.is_some() {
            true => self.near + field::INTERRUPTION,
            false => self.process + field::CURRENT,
        };
        let number = self.next;
        let Some(doing) = self.errands.running_mut().and_then(|errand| errand.doing.as_mut()) else { return };
        if doing.progress.is_none() {
            self.next += 1;
            doing.progress = Some(Progress::Procedure(number));
            write(read(errand, 0x10), 0x20, kept_step(number));
        }
    }

    /// Changes what neither side decides here: how far the steps are, what a scene says, and the like.
    fn disturb(&mut self, random: &mut Random) {
        let actor = self.actor();
        if random.below(3) == 0 {
            let marks = Marks::from_bits_truncate(random.number() as u8);
            self.errands.marks = marks;
            let others = read::<u8>(self.process, field::MARKS) & !ALL_MARKS;
            write(self.process, field::MARKS, others | marks.bits());
        }
        if random.below(8) == 0
            && let Some(errand) = &mut self.errands.current
        {
            errand.manner.flags ^= Flags::from_bits_retain([1 << 9, 1 << 21, 1 << 20][random.below(3) as usize]);
            write(self.process, field::CURRENT + 0x24, errand.manner.flags.bits());
        }
        if random.below(8) == 0 && self.errands.command.package.is_some() {
            // As after an attack.
            self.errands.command.kind = None;
            write(self.nearest, field::COMMAND, 0_u32);
        }
        let flags: u32 = read(actor, field::SCENE_FLAGS);
        self.errands.has_scene_package = random.below(8) == 0;
        self.errands.is_mounting = random.below(12) == 0;
        let ours = u32::from(self.errands.has_scene_package) | u32::from(self.errands.is_mounting) << 3;
        write(actor, field::SCENE_FLAGS, flags & !0b1001 | ours);
        if facts().closeness == Closeness::High && random.below(10) == 0 {
            let stays_for = random.between(0.0, 6.0);
            self.errands.command.stays_for = stays_for;
            write(self.nearest, field::STAYS_FOR, stays_for);
        }
        let hours: Object = read(self.process, 0);
        if random.below(6) == 0 && hours != 0 {
            let hour = facts().now.hour as i32;
            self.errands.checked_hour = Some(hour);
            write(hours, 0, hour);
        }
        if random.below(6) == 0 {
            let plays_end = facts().closeness.is_near() && random.below(4) == 0;
            self.errands.plays_end = plays_end;
            write(self.near, field::PLAYS_END, plays_end);
        }
    }

    /// They are in another place without having walked there.
    fn moves(&mut self) {
        let (game, actor) = (self.game, self.actor());
        self.both(
            "move",
            |errands, world| errands.update_start(world),
            |_| call!(game, 0x1_40da_a230, fn(Object), actor),
        );
    }

    /// Does one thing of many on both sides.
    fn act(&mut self, random: &mut Random) -> &'static str {
        let (game, actor, process) = (self.game, self.actor(), self.process);
        let is_high = facts().closeness == Closeness::High;
        match random.below(if is_high { 15 } else { 11 }) {
            0..3 => {
                self.both(
                    "check",
                    |errands, world| {
                        errands.check(world);
                    },
                    |_| {
                        call!(game, 0x1_40e2_8f80, fn(Object, Object, bool) -> bool, process, actor, false);
                    },
                );
                "check"
            }
            3 => {
                self.evaluate("reconsider", true, false, |errands, world| errands.reconsider(world));
                "reconsider"
            }
            4 => {
                self.evaluate("restart", true, true, |errands, world| errands.restart(world));
                "restart"
            }
            5 => {
                let begins_anew = random.below(3) == 0;
                let asked = if begins_anew { Asked::ToBeginAnew } else { Asked::ToLook };
                self.evaluate("ask", false, begins_anew, |errands, world| errands.ask(asked, world));
                "ask"
            }
            6 | 7 => self.give(random),
            8 => {
                let keeps_talking = random.below(2) == 0;
                self.both(
                    "end an interruption",
                    |errands, world| errands.end_interruption(keeps_talking, world),
                    |_| call!(game, 0x1_40d8_92e0, fn(Object, bool), actor, keeps_talking),
                );
                "end an interruption"
            }
            9 | 10 => {
                let is_new = random.below(2) == 0;
                write(process, field::IS_BEING_PLACED, false);
                self.both(
                    "finish a step",
                    |errands, world| {
                        errands.rechecks(is_new, world);
                        errands.finish_step(world);
                    },
                    |_| {
                        call!(
                            game,
                            0x1_40e3_07b0,
                            fn(Object, Object, bool, bool, f32),
                            process,
                            actor,
                            is_new,
                            false,
                            0.1
                        );
                    },
                );
                "finish a step"
            }
            11 | 12 => self.command(random),
            13 => {
                self.both(
                    "stay",
                    |errands, world| errands.stay_for_command(world),
                    |_| call!(game, 0x1_40d8_bb70, fn(Object), actor),
                );
                "stay"
            }
            _ => {
                let mode = [None, Some(CommandMode::World), Some(CommandMode::Workshop)][random.below(3) as usize];
                self.both(
                    "listen",
                    |errands, world| errands.set_command_mode(mode, world),
                    |_| {
                        call!(
                            game,
                            0x1_40e3_af60,
                            fn(Object, bool, bool, Object),
                            process,
                            mode.is_some(),
                            mode == Some(CommandMode::Workshop),
                            actor
                        );
                    },
                );
                "listen"
            }
        }
    }

    /// Gives somebody a package that the game made.
    fn give(&mut self, random: &mut Random) -> &'static str {
        let (game, actor, process) = (self.game, self.actor(), self.process);
        let is_near = facts().closeness.is_near();
        let (made, theirs) = self.make(random);
        let remembers = random.below(2) == 0;
        let is_created = random.below(4) > 0;
        let priority = if random.below(2) == 0 && is_near { Priority::First } else { Priority::Replaces };
        self.both(
            "give",
            |errands, world| {
                if remembers {
                    errands.remember(world);
                }
                errands.give(made, priority, is_created, world);
            },
            |_| {
                if remembers {
                    call!(game, 0x1_40e2_bb90, fn(Object, Object), process, actor);
                }
                call!(
                    game,
                    0x1_40d9_6c70,
                    fn(Object, Object, bool, bool, bool),
                    actor,
                    theirs,
                    priority == Priority::First,
                    is_created,
                    false
                );
            },
        );
        "give"
    }

    fn evaluate(
        &mut self,
        what: &'static str,
        is_immediate: bool,
        begins_anew: bool,
        ours: impl FnOnce(&mut Errands<u32>, &mut Ours<'_>),
    ) {
        const EVALUATE: usize = 0x1_40d7_f980;
        let (game, actor) = (self.game, self.actor());
        self.both(what, ours, |_| call!(game, EVALUATE, fn(Object, bool, bool), actor, is_immediate, begins_anew));
    }

    /// Sends somebody somewhere, or lets them use something.
    fn command(&mut self, random: &mut Random) -> &'static str {
        let (game, actor) = (self.game, self.actor());
        let packages = self.theirs.records.forms.packages.iter();
        // Nobody can do a template itself.
        let packages: Vec<_> = packages.filter(|package| package.data.kind == Kind::Custom.number()).take(40).collect();
        let package = packages[random.below(40) as usize].id;
        let kind = CommandKind::ALL[random.below(CommandKind::ALL.len() as u32) as usize];
        let (id, key, goal) = self.things[random.below(4) as usize];
        let goes = random.below(2) == 0;
        let record = self.theirs.package(package);
        let (place, function) =
            if goes { (global::TRAVEL_PACKAGE, 0x1_40d8_2300) } else { (global::ACTIVATE_PACKAGE, 0x1_40d8_2540) };
        write(place, 0, record);
        let link = Link::new(package);
        self.both(
            "command",
            |errands, world| {
                if goes {
                    errands.go_for_command(link, kind, (key, id), world);
                } else {
                    errands.use_for_command(link, kind, (key, id), world);
                }
            },
            |_| {
                // The game changes the record afterwards, for the next time that somebody gets this package: whether the
                // weapon is drawn now. Ours never change.
                let flags: u32 = read(record, 0x20);
                call!(game, function, fn(Object, Object, u32), actor, goal, kind.number());
                write(record, 0x20, flags);
            },
        );
        "command"
    }
}

fn write_target(both: &Both<'_>, object: Object, target: &PackageTarget) {
    let (kind, value) = match target.who {
        TargetChoice::Reference(Some(link)) => (0_u8, handle(both.game, both.thing(link.id).unwrap())),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Alias(alias) => (4, alias),
        _ => unreachable!(),
    };
    write(object, 0, kind);
    write(object, 8, u64::from(value));
}

/// What the game keeps of a step, which only notes when it is stopped.
fn kept_step(number: u32) -> Object {
    extern "win64" fn stop(step: Object, _: Object) {
        note(Line::Stop(read(step, 8)));
    }
    extern "win64" fn no_name(_: Object) -> *const usize {
        // So the game does not know how to free it.
        &0
    }
    let (class, step) = (room(0x20), room(2));
    write(class, 8, (stop as *const c_void).expose_provenance());
    write(class, 5 * 8, (no_name as *const c_void).expose_provenance());
    write(step, 0, class);
    write(step, 8, number);
    step
}

/// A list of packages of the owner's plugin that stands for what people do by default.
fn default_list() -> Link<FormList> {
    static LIST: OnceLock<Link<FormList>> = OnceLock::new();
    *LIST.get_or_init(|| {
        let people = records().forms.people.iter();
        let lists = people.filter_map(|person| person.data.special_packages.default);
        let counted = lists.fold(BTreeMap::<FormId, u32>::new(), |mut counted, list| {
            *counted.entry(list.id).or_default() += 1;
            counted
        });
        Link::new(*counted.iter().max_by_key(|(_, count)| **count).unwrap().0)
    })
}

/// The aliases of the owner's quests that give packages.
fn giving_aliases() -> Vec<&'static AliasGifts> {
    let quests = records().forms.quests.iter();
    let gifts = quests.flat_map(|quest| &quest.data.aliases).map(|alias| &alias.gifts);
    gifts.filter(|gifts| !gifts.packages.is_empty() || gifts.special_packages != SpecialPackages::default()).collect()
}

/// People of the owner's game live through made-up days.
#[test]
#[ignore = "needs private/kit and private/data"]
fn people_have_the_same_packages() {
    /// How often something happens to each of them, about once an hour.
    const DAYS_AND_NIGHTS: usize = 100;
    let game = made_up_game();
    let people: Vec<_> = records().forms.people.iter().filter(|person| !person.data.packages.is_empty()).collect();
    let gifts = giving_aliases();
    let count = if std::env::var_os("F4_ALL_PEOPLE").is_some() { people.len() } else { 300 };
    let mut happened = BTreeMap::<&str, u32>::new();
    let mut saved = 0;
    for number in 0..count {
        let random = &mut Random::new(number as u32 + 1);
        let person = people[number * people.len() / count];
        let closeness = [Closeness::High, Closeness::High, Closeness::MiddleHigh, Closeness::MiddleLow, Closeness::Low]
            [random.below(5) as usize];
        let aliases = (0..random.below(3)).map(|_| gifts[random.below(gifts.len() as u32) as usize]).collect();
        KNOWN.with_borrow_mut(|known| known.retain(|&id, _| id < 0xff00_0000 && !THINGS.contains(&id)));
        let mut both = Both::new(&game, &person.data, aliases, closeness);
        let (mut hour, mut day) = (random.between(0.0, 24.0), 3);
        for _ in 0..DAYS_AND_NIGHTS {
            hour += random.between(0.0, 2.5);
            if hour >= 24.0 {
                (hour, day) = (hour - 24.0, day + 1);
            }
            let weekday = Weekday::ALL[day % 7];
            let now = schedule::Moment { month: 4, day: day as u8, weekday, hour };
            let facts = any_facts(random, now, closeness, both.errands.target.is_some());
            both.set(facts);
            both.disturb(random);
            if random.below(2) == 0 {
                both.begin_steps();
            }
            if random.below(4) == 0 {
                both.moves();
            }
            *happened.entry(both.act(random)).or_default() += 1;
            both.goes_on();
            if random.below(3) == 0 {
                saved += both.save();
            }
        }
    }
    assert!(saved > 1000 && happened.values().all(|&count| count > 100), "{saved} {happened:?}");
}

/// The packages in a `BSScrapArray`.
fn packages_in(array: Object) -> Vec<FormId> {
    let (packages, count): (Object, u32) = (read(array, 8), read(array, 0x18));
    (0..count as usize).map(|place| id_of(read(packages, place * 8))).collect()
}

/// People have the same packages for each moment, and would have begun the same while nobody looked.
#[test]
#[ignore = "needs private/kit and private/data"]
fn moments_and_missed_days_have_the_same_packages() {
    const SPECIAL: [(Occasion, usize); 6] = [
        (Occasion::Spectacle, 0x1_405b_37d0),
        (Occasion::Corpse, 0x1_405b_3830),
        (Occasion::GuardWarning, 0x1_405b_3890),
        (Occasion::Combat, 0x1_405b_38f0),
        (Occasion::FollowerOrder, 0x1_405b_3950),
        (Occasion::Elevator, 0x1_405b_3970),
    ];
    const MISSED: usize = 0x1_40d8_ca80;
    const MAKE_ARRAY: usize = 0x1_40dd_fe40;
    const LAST_TIME: usize = 0x50;
    const CHANGE: usize = 0x1_40e2_a5f0;

    let game = made_up_game();
    let forms = &records().forms;
    // Those with something to miss.
    let must_complete = |package: &Link<Package>| {
        let flags = forms.get(*package).map_or(0, |package| package.data.flags);
        Flags::from_bits_retain(flags).contains(Flags::MUST_COMPLETE)
    };
    let all = forms.people.iter().filter(|person| !person.data.packages.is_empty());
    let (busy, others): (Vec<_>, Vec<_>) = all.partition(|person| person.data.packages.iter().any(must_complete));
    // The plugin has few lists for special moments, so people get any lists of packages for these.
    let is_package = |link: &Link<Any>| forms.packages.get(link.id).is_some();
    let lists = forms.lists.iter().filter(|list| list.data.forms.iter().flatten().any(is_package));
    let lists: Vec<_> = lists.map(|list| Link::new(list.id)).collect();
    let any_lists = |random: &mut Random| {
        let mut list = || (random.below(3) > 0).then(|| lists[random.below(lists.len() as u32) as usize]);
        SpecialPackages {
            default: None,
            spectator: list(),
            sees_body: list(),
            guard_warns: list(),
            enters_combat: list(),
            follower_order: list(),
            elevator: list(),
        }
    };
    let gifts = giving_aliases();
    let (mut found, mut missed_ones) = ([0; 6], 0);
    for number in 0..500 {
        let random = &mut Random::new(number + 1);
        let people = if random.below(3) == 0 { &others } else { &busy };
        let mut person = people[random.below(people.len() as u32) as usize].data.clone();
        person.special_packages = any_lists(random);
        let person: &Person = Box::leak(Box::new(person));
        let aliases = (0..random.below(4)).map(|_| {
            let mut gifts = gifts[random.below(gifts.len() as u32) as usize].clone();
            gifts.special_packages = if random.below(2) == 0 { any_lists(random) } else { SpecialPackages::default() };
            &*Box::leak(Box::new(gifts))
        });
        let aliases = aliases.collect();
        KNOWN.with_borrow_mut(|known| known.retain(|&id, _| id < 0xff00_0000 && !THINGS.contains(&id)));
        let both = Both::new(&game, person, aliases, Closeness::Low);
        let record: Object = read(both.actor(), field::BASE);
        for _ in 0..25 {
            let (day, hour) = (1 + random.below(30), random.between(0.0, 24.0));
            let weekday = Weekday::ALL[random.below(7) as usize];
            let now = schedule::Moment { month: 1 + random.below(12) as u8, day: day as u8, weekday, hour };
            let facts = any_facts(random, now, Closeness::Low, false);
            both.set(facts);
            let forms = &both.theirs.records.forms;
            let world = both.world();
            for ((occasion, address), found) in SPECIAL.into_iter().zip(&mut found) {
                let theirs = call!(game, address, fn(Object, Object) -> Object, record, both.actor());
                let ours = world.choose(Some(occasion), &DoneToday::default());
                assert_eq!(ours.map_or(FormId(0), |link| link.id), id_of(theirs), "{occasion:?} {facts:?}");
                *found += u32::from(theirs != 0);
            }

            // They have one of the packages from an alias or of their own, or none.
            let candidates =
                Candidates { forms, aliases: &both.aliases, person: both.record, default: Some(default_list()) };
            let given = both.aliases.iter().flat_map(|gifts| gifts.packages.iter().flatten().map(|link| link.id));
            let own = both.record.packages.iter().map(|link| link.id);
            let all: Vec<_> = given.chain(own).filter(|&id| forms.packages.get(id).is_some()).collect();
            let current = all.get(random.below(all.len() as u32 + 1) as usize).copied();
            let theirs = current.map_or(0, |id| both.theirs.package(id));
            call!(game, CHANGE, fn(Object, Object, Object), both.process, theirs, both.actor());
            let current = current.map(|id| Chosen::Record(Link::new(id)));

            let back = random.below(40) as u8;
            let (mut day, mut month, mut year) = (now.day, now.month, 77);
            for _ in 0..back {
                if day > 1 {
                    day -= 1;
                } else {
                    day = 28;
                    (month, year) = if month > 1 { (month - 1, year) } else { (12, year - 1) };
                }
            }
            let packed = (year as u32) << 13 | u32::from(month) << 9 | u32::from(day);
            write(both.process, LAST_TIME, packed);
            let array = room(8);
            call!(game, MAKE_ARRAY, fn(Object) -> Object, array);
            call!(game, MISSED, fn(Object, Object), both.actor(), array);

            let from = Date { year, month, day, hour: 0 };
            let until = Date { year: 77, month: now.month, day: now.day, hour: now.hour as u8 };
            let ours = missed(&candidates.missable(current.as_ref()), from, until, weekday);
            // What they do now was not missed.
            let ours = ours.iter().map(|package| package.id);
            let ours: Vec<_> = ours.filter(|&id| current.as_ref().is_none_or(|current| current.id() != id)).collect();
            assert_eq!(ours, packages_in(array), "{from:?} {until:?} {weekday:?} {current:?}");
            missed_ones += ours.len();
        }
    }
    assert!(missed_ones > 100 && found.iter().all(|&count| count > 100), "{missed_ones} {found:?}");
}

/// What people did on other days is forgotten at the same time, and some of today, too.
#[test]
#[ignore = "needs private/kit and private/data"]
fn the_same_packages_count_as_done() {
    const ADD: usize = 0x1_40da_6e10;
    const FORGET: usize = 0x1_4008_bc20;
    let game = made_up_game();
    let person = records().forms.people.iter().next().unwrap();
    KNOWN.with_borrow_mut(|known| known.retain(|id, _| !THINGS.contains(id)));
    let mut both = Both::new(&game, &person.data, Vec::new(), Closeness::Low);
    let random = &mut Random::new(3);
    let now = schedule::Moment { month: 1, day: 1, weekday: Weekday::Monday, hour: 1.0 };
    both.set(any_facts(random, now, Closeness::Low, false));
    let packages: Vec<_> = records().packages.keys().copied().collect();
    let (mut kept, mut forgotten) = (0, 0);
    for _ in 0..3000 {
        let day = random.below(3) as u8;
        if random.below(4) > 0 {
            let package = packages[random.below(packages.len() as u32) as usize];
            both.errands.done_today.add(package, day);
            call!(game, ADD, fn(Object, Object, u8), both.actor(), both.theirs.package(package), day);
        } else {
            let before = both.errands.done_today.iter().count();
            both.errands.done_today.forget_old(day, &records().forms);
            let after = both.errands.done_today.iter().count();
            call!(game, FORGET, fn(Object, u8), read(both.actor(), field::EXTRA), day);
            (kept, forgotten) = (kept + after, forgotten + before - after);
        }
        assert_eq!(both.our_state().done_today, both.their_state().done_today);
    }
    assert!(kept > 100 && forgotten > 100, "{kept} {forgotten}");
}

/// Packages with all kinds of times are missed alike.
#[test]
#[ignore = "needs private/kit and private/data"]
fn made_up_schedules_are_missed_alike() {
    const MISSED: usize = 0x1_40db_a630;
    const MAKE_ARRAY: usize = 0x1_40dd_fe40;
    const FLAGS: usize = 0x20;
    const SCHEDULE: usize = 0x50;
    /// An hour, a day, a month and a year.
    type Dating = [i32; 4];

    let game = made_up_game();
    let records = records();
    let (model, (version, data)) =
        (records.forms.packages.iter().next().unwrap(), records.packages.values().next().unwrap());
    // Six packages of the game that get other times again and again.
    let objects: Vec<Object> = (0..6)
        .map(|id| {
            let object = alone(|| game.load_form(Package::TAG, *version, data).address);
            write(object, 0x14, id + 1);
            object
        })
        .collect();
    let random = &mut Random::new(11);
    let (mut all, mut some) = (0, 0);
    for _ in 0..20_000 {
        let mut ours = Vec::new();
        for (id, &object) in (1..).zip(&objects) {
            let schedule = Schedule {
                month: if random.below(2) == 0 { 0 } else { random.integer_between(1, 12) as i8 },
                day_of_week: random.integer_between(-1, 10) as i8,
                date: if random.below(2) == 0 { 0 } else { random.integer_between(1, 31) as i8 },
                hour: random.integer_between(-1, 23) as i8,
                minute: [0, 30][random.below(2) as usize],
                minutes: 60,
            };
            let Schedule { month, day_of_week, date, hour, minute, minutes } = schedule;
            let flags = if random.below(5) == 0 { Flags::ONCE_PER_DAY } else { Flags::MUST_COMPLETE };
            write(object, SCHEDULE, [month, day_of_week, date, hour, minute]);
            write(object, SCHEDULE + 8, minutes);
            write(object, FLAGS, flags.bits());
            let mut form = model.clone();
            form.id = FormId(id);
            (form.data.schedule, form.data.flags) = (schedule, flags.bits());
            ours.push(form);
        }
        let mut date = |year: i32| Date {
            year,
            month: 1 + random.below(12) as u8,
            day: 1 + random.below(28) as u8,
            hour: random.below(24) as u8 * u8::from(random.below(4) > 0),
        };
        let (from, mut until) = (date(77), date(77));
        // Mostly the days are near each other.
        if random.below(4) > 0 {
            (until.month, until.day) = (from.month, from.day + random.below(4) as u8);
        } else if random.below(3) == 0 {
            until.year = 78;
        }
        let weekday = Weekday::ALL[random.below(7) as usize];
        let arrays = [room(8), room(8)];
        for array in arrays {
            call!(game, MAKE_ARRAY, fn(Object) -> Object, array);
        }
        write(arrays[0], 8, objects.as_ptr().expose_provenance());
        write(arrays[0], 0x18, objects.len() as u32);
        let dating = |date: Date| -> Dating { [date.hour.into(), date.day.into(), date.month.into(), date.year] };
        let [mut start, end] = [from, until].map(dating);
        call!(
            game,
            MISSED,
            fn(Object, Object, Object, &mut Dating, &Dating, u32, Object),
            0,
            arrays[0],
            arrays[1],
            &mut start,
            &end,
            weekday as u32,
            0
        );
        let ours: Vec<_> =
            missed(&ours.iter().collect::<Vec<_>>(), from, until, weekday).iter().map(|it| it.id).collect();
        assert_eq!(ours, packages_in(arrays[1]), "{from:?} {until:?} {weekday:?}");
        all += usize::from(ours.len() > 3);
        some += usize::from((1..=3).contains(&ours.len()));
    }
    assert!(all > 1000 && some > 1000, "{all} {some}");
}

/// Every action ends after the same step, and has room for as many.
#[test]
#[ignore = "needs private/kit"]
fn actions_have_as_many_steps() {
    const IS_DONE: usize = 0x1_40e2_a570;
    /// Counts the steps with the end.
    const STEPS: usize = 0x1_40f0_2c80;

    let game = game();
    let (process, package) = (room(0x20), room(0x20));
    write(process, field::CURRENT + 8, package);
    for &action in Action::ALL {
        write(package, ACTION, action.number());
        assert_eq!(action.last_step() as i32 + 1, call!(game, STEPS, fn(i32) -> i32, action.number()), "{action:?}");
        for step in 0..=action.last_step() {
            write(process, field::CURRENT + 0x1c, step);
            let is_done = call!(game, IS_DONE, fn(Object) -> bool, process);
            assert_eq!(is_done, step == action.steps(), "{action:?} {step}");
        }
    }
}
