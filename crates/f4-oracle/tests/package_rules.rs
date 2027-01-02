//! `f4_ai`'s rules of packages and its conditions against the game.
//!
//! What the game asks the world is answered by the functions here. They make the answer out of the numbers in the
//! question, and so do ours, so that both sides have the same made-up world.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    sync::{MutexGuard, Once},
};

use f4_ai::{
    conditions::{Argument, OtherForms, ParameterKind, Question, Scope, Signature, Surroundings, halves},
    packages::{
        inputs::{self, Inputs},
        rules::{
            Circumstances, attacks, can_run,
            causes::{CauseId, Causes},
            check_everyday, everyday,
            flags::{Behavior, Flags, Manner, Speed},
            kind::{Action, Aim, Kind, Parts},
            objects::ObjectKind,
            schedule::{self, Moment, Weekday},
        },
    },
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    color::ColorForm,
    condition::{Condition, Conditions, ParametersAre, Subject, Value},
    global::Global,
    keyword::Keyword,
    load_order::{Plugin, Slot},
    package::{FlagChanges, Package, PackageTarget, Schedule, TargetChoice},
    quest::Quest,
    race::Race,
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_world::{ActorKey, Reference, ReferenceKey, References};

/// The newest version of the editor's format.
const VERSION: u16 = 131;
const PACKAGE: Tag = Package::TAG;

/// An object of the game that it only reads a few fields of.
type Fake = [u64; 0x92];

/// Where a form has its type and its number, and where a reference has its base.
const TYPE: usize = 0x1a;
const NUMBER: usize = 0x14;
const BASE: usize = 0xe0;
/// Types of forms: a label, an object in the world, and an actor.
const KEYWORD: u8 = 4;
const OBJECT: u8 = 0x40;
const ACTOR: u8 = 0x41;

thread_local! {
    /// The made-up forms and references of the game, by their numbers. They are never freed.
    static OBJECTS: RefCell<HashMap<u32, usize>> = RefCell::default();
    /// Whether the game finds made-up forms by their numbers. It finds none otherwise.
    static FINDS_FORMS: Cell<bool> = const { Cell::new(false) };
    /// What the function of a condition was last asked by the game.
    static ASKED: Cell<Option<Asked>> = const { Cell::new(None) };
    /// What it answers.
    static ANSWER: Cell<Option<f32>> = const { Cell::new(None) };
    /// Whether the person has something linked, in the tests for packages.
    static HAS_LINK: Cell<Option<bool>> = const { Cell::new(None) };
    /// Whether the person did the package today.
    static WAS_DONE: Cell<bool> = const { Cell::new(false) };
}

/// What the game asks a function: whom it is about, the target, and the parameters, as they are in memory.
#[derive(Clone, Copy, Debug)]
struct Asked {
    subject: usize,
    target: usize,
    parameters: [usize; 2],
}

/// Another number that follows from two. It is 0, which means nothing, for some.
fn mix(left: u32, right: u32) -> u32 {
    let mixed = (left ^ right.rotate_left(16)).wrapping_mul(0x9e37_79b1).wrapping_add(right);
    present(mixed >> 8 | 1)
}

/// The number, or 0 if nothing in the made-up world has it.
fn present(number: u32) -> u32 {
    if number.is_multiple_of(7) { 0 } else { number }
}

fn is_actor(number: u32) -> bool {
    !number.is_multiple_of(3)
}

/// The game's made-up form or reference with a number. There is none for 0.
fn object(number: u32) -> usize {
    if number == 0 {
        return 0;
    }
    OBJECTS.with_borrow_mut(|objects| {
        *objects.entry(number).or_insert_with(|| {
            let address = Box::leak(Box::new([0_u64; 0x92])).as_mut_ptr().expose_provenance();
            let kind = if is_actor(number) { ACTOR } else { OBJECT };
            // SAFETY: these places are in the new object.
            unsafe {
                write(address, TYPE, kind);
                write(address, NUMBER, number);
                write(address, COMBAT_TARGET, mix(number, 1));
                write(address, KILLER, mix(number, 2));
                write(address, GLOBAL_VALUE, number as f32 / 8.0);
                // As if many held on to it, so that the game never frees it.
                write(address, HOLDERS, 0x100_u32);
            }
            address
        })
    })
}

/// Where an actor has the handles of whom they fight and of who killed them, and a global its value.
const COMBAT_TARGET: usize = 0x380;
const KILLER: usize = 0x384;
const GLOBAL_VALUE: usize = 0x30;
/// Where a reference counts who holds on to it.
const HOLDERS: usize = 0x28;

/// The number of a made-up object, or 0 for none.
fn number_of(object: usize) -> u32 {
    // SAFETY: the callers have objects from `object`, and nothing at 0.
    if object == 0 { 0 } else { unsafe { GameForm { address: object }.get(NUMBER) } }
}

/// Writes into an object of the game.
///
/// # Safety
///
/// There must be a `T` at this place, which nothing else uses now.
unsafe fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Stands for `GetSmartPointer`, which finds what a handle means.
unsafe extern "win64" fn find_by_handle(handle: *const u32, found: *mut usize) {
    // SAFETY: the game passes a handle, which is a number here, and room for a pointer.
    unsafe {
        *found = object(present(*handle));
        if *found != 0 {
            write(*found, HOLDERS, 0x100_u32);
        }
    }
}

/// Stands for `Actor::GetActorHandle`.
unsafe extern "win64" fn handle_of(actor: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *handle = number_of(actor) };
    handle
}

unsafe extern "win64" fn find_form(number: u32) -> usize {
    if FINDS_FORMS.get() { object(present(number)) } else { 0 }
}

unsafe extern "win64" fn no_file(_: usize, _: i32) -> usize {
    0
}

unsafe extern "win64" fn keep_number(_: *mut u32, _: usize) {}

/// Stands for `GetLinkedRef`.
unsafe extern "win64" fn find_linked(reference: usize, label: usize) -> usize {
    match HAS_LINK.get() {
        Some(has_link) => object(u32::from(has_link)),
        None => object(linked(number_of(reference), number_of(label))),
    }
}

fn linked(reference: u32, label: u32) -> u32 {
    mix(reference, label.wrapping_add(3))
}

/// Stands for `TESQuest::GetAliasedRef`.
unsafe extern "win64" fn find_alias(quest: usize, found: *mut u32, alias: u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = mix(number_of(quest), alias) };
    found
}

/// Stands for `BGSStoryEventManager::GetEventMemberIndex`. It gives -1 for what the event does not have.
unsafe extern "win64" fn find_member(_: usize, _: u32, member: u32) -> u32 {
    if member.is_multiple_of(5) { u32::MAX } else { member }
}

/// Stands for `BGSStoryEvent::QRef`.
unsafe extern "win64" fn member_reference(event: *const u32, found: *mut u32, member: u32) -> *mut u32 {
    // SAFETY: the game passes the event of the test, and room for a handle.
    unsafe { *found = mix(*event, member) };
    found
}

/// Stands for `BGSPackageDataRef::GetRefOrContainer`.
unsafe extern "win64" fn input_reference(input: usize, found: *mut u32, person: *const usize) -> *mut u32 {
    // SAFETY: the game passes such an input, whose target is here, and the person at the start of what follows.
    unsafe {
        let target = GameForm { address: GameForm { address: input }.get(0x18) };
        *found = mix(number_of(*person), target.get(0x10));
    }
    found
}

/// Stands for `BGSPackageDataObjectList::GetRefOrContainer`.
unsafe extern "win64" fn list_reference(input: usize, found: *mut u32, person: *const usize) -> *mut u32 {
    // SAFETY: as for `input_reference`, but the input has a distance.
    unsafe { *found = mix(number_of(*person), GameForm { address: input }.get(0x38)) };
    found
}

/// Stands for `BGSSaveGameBuffer::SaveFormID`, which has a test of its own.
unsafe extern "win64" fn save_form(buffer: *mut u8, form: usize, _: u32) {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    writer.form(FormId(number_of(form)));
    let buffer = buffer.expose_provenance();
    // SAFETY: the buffer has its data, and how much there is, at these places. That of the test has enough room.
    unsafe {
        let (data, length): (usize, u32) = {
            let buffer = GameForm { address: buffer };
            (buffer.get(0x8), buffer.get(0x14))
        };
        write(data, length as usize, <[u8; 3]>::try_from(writer.finish()).unwrap());
        write(buffer, 0x14, length + 3);
    }
}

/// Stands for `BGSLoadGameBuffer::LoadFormID` for an actor, which has a test of its own.
unsafe extern "win64" fn load_actor(buffer: usize, handle: *mut u32) -> bool {
    /// Where the buffer has its data, and how much of it was read.
    const DATA: usize = 0x8;
    const PLACE: usize = 0x24;
    // SAFETY: the buffer of the test has both, and the game passes room for a handle.
    unsafe {
        let it = GameForm { address: buffer };
        let (data, place): (usize, u32) = (it.get(DATA), it.get(PLACE));
        let code: [u8; 3] = GameForm { address: data }.get(place as usize);
        write(buffer, PLACE, place + 3);
        *handle = Reader::new(&code, &FormNumbers::default(), 68).form().unwrap().0;
    }
    true
}

/// Stands for all functions for conditions.
unsafe extern "win64" fn answer(about: *const [usize; 2], first: usize, second: usize, result: *mut f32) -> bool {
    // SAFETY: the game passes what the function is asked about, which begins with the subject and the target.
    let [subject, target] = unsafe { *about };
    ASKED.set(Some(Asked { subject, target, parameters: [first, second] }));
    if let Some(answer) = ANSWER.get() {
        // SAFETY: the game passes room for the answer.
        unsafe { *result = answer };
    }
    ANSWER.get().is_some()
}

unsafe extern "win64" fn was_done_today(_: usize, _: usize) -> bool {
    WAS_DONE.get()
}

/// The game in the made-up world.
///
/// Other functions stand there for the rest of the process, so all tests here take the game from this one.
fn made_up_world() -> MutexGuard<'static, Game> {
    const REPLACED: [(usize, *const c_void); 16] = [
        (0x1_4000_ac90, find_by_handle as *const c_void),
        (0x1_4000_ab60, find_by_handle as *const c_void),
        (0x1_4002_3740, find_by_handle as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_4015_3690, no_file as *const c_void),
        (0x1_4015_49f0, keep_number as *const c_void),
        (0x1_4048_1000, find_linked as *const c_void),
        (0x1_405d_cf60, find_alias as *const c_void),
        (0x1_407e_d300, find_member as *const c_void),
        (0x1_407e_c6d0, member_reference as *const c_void),
        (0x1_406b_1380, input_reference as *const c_void),
        (0x1_406a_f360, list_reference as *const c_void),
        (0x1_4008_be50, was_done_today as *const c_void),
        (0x1_40d0_9aa0, save_form as *const c_void),
        (0x1_40d8_9690, handle_of as *const c_void),
        (0x1_4001_de60, load_actor as *const c_void),
    ];
    static ONCE: Once = Once::new();

    let mut game = game();
    ONCE.call_once(|| {
        for (address, function) in REPLACED {
            // SAFETY: the functions here have the signatures of those that they replace.
            unsafe { game.replace(address, function) };
        }
        for function in 0..FUNCTIONS {
            let place = game.global::<usize>(FUNCTION_TABLE + function * FUNCTION_SIZE + 0x40);
            // SAFETY: each entry of the game's table of functions has the one for conditions there, if there is one.
            unsafe {
                if *place != 0 {
                    *place = (answer as *const c_void).expose_provenance();
                }
            }
        }
    });
    FINDS_FORMS.set(false);
    HAS_LINK.set(None);
    WAS_DONE.set(false);
    ANSWER.set(None);
    ASKED.set(None);
    game
}

/// The game's table of functions for scripts and conditions.
const FUNCTION_TABLE: usize = 0x1_436f_6dd0;
const FUNCTION_SIZE: usize = 0x50;
const FUNCTIONS: usize = 818;

/// Gives the records of one type in the owner's plugins to `use_record`.
fn each_record(wanted: Tag, mut use_record: impl FnMut(&Record<'_>)) {
    fn visit(items: Items<'_>, wanted: Tag, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == wanted => use_record(&record),
                Item::Record(_) => {}
                // Packages and races are only in groups of their own.
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if tag != wanted) => {}
                Item::Group(group) => visit(group.items, wanted, use_record),
            }
        }
    }
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, wanted, &mut use_record);
    }
}

/// Reads a record and leaves links as they are in it, as the game does at first.
fn read<T: FormType>(version: u16, data: &[u8]) -> T {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let record = Record::new(T::TAG, 0x800, version, data);
    Form::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], tag, &[0; 2], value].concat();
    };
    [tag, &size.to_le_bytes()[..], value].concat()
}

/// A package as the game reads it, with these numbers. It has neither inputs nor steps.
fn package_data(flags: u32, kind: i8, kind_flags: u16, schedule: &Schedule) -> Vec<u8> {
    let Schedule { month, day_of_week, date, hour, minute, minutes } = *schedule;
    let mut numbers = flags.to_le_bytes().to_vec();
    numbers.extend([kind as u8, 0, 2, 0, 0xff, 0xff]);
    numbers.extend(kind_flags.to_le_bytes());
    let mut times = [month, day_of_week, date, hour, minute, 0, 0, 0].map(|number| number as u8).to_vec();
    times.extend(minutes.to_le_bytes());
    [field(b"PKDT", &numbers), field(b"PSDT", &times)].concat()
}

const ANY_TIME: Schedule = Schedule { month: 0, day_of_week: -1, date: 0, hour: -1, minute: 0, minutes: 0 };

/// Sets the game's calendar. The day of the week follows from the days that have passed.
fn set_time(game: &Game, now: &Moment) {
    const CALENDAR: usize = 0x1_458d_0ac0;
    thread_local! {
        static PLACES: [usize; 4] = {
            let mut calendar: Fake = [0; 0x92];
            // The month, the day, the hour and the days that have passed.
            let globals = [0x10, 0x18, 0x20, 0x28].map(|offset| {
                let global = Box::leak(Box::new([0_u64; 0x92])).as_mut_ptr().expose_provenance();
                calendar[offset / 8] = global as u64;
                global
            });
            let calendar = Box::leak(Box::new(calendar)).as_mut_ptr().expose_provenance();
            CALENDAR_OBJECT.set(calendar);
            globals
        };
        static CALENDAR_OBJECT: Cell<usize> = const { Cell::new(0) };
    }
    let weekday = Weekday::ALL.iter().position(|&day| day == now.weekday).unwrap();
    let values = [now.month.into(), now.day.into(), now.hour, (weekday + 7) as f32];
    PLACES.with(|places| {
        for (&global, value) in places.iter().zip(values) {
            // SAFETY: the globals of this test have their values there.
            unsafe { write(global, GLOBAL_VALUE, value) };
        }
    });
    // SAFETY: the game has a pointer to its calendar there.
    unsafe { *game.global::<usize>(CALENDAR) = CALENDAR_OBJECT.get() };
}

/// Every day of a year, which begins with a Monday here.
fn days() -> impl Iterator<Item = (u8, u8, Weekday)> {
    const DAYS: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let dates = (1..).zip(DAYS).flat_map(|(month, days)| (1..=days).map(move |day| (month, day)));
    dates.zip(Weekday::ALL.into_iter().cycle().skip(1)).map(|((month, day), weekday)| (month, day, weekday))
}

/// The game's `QualifyAsCurrentPackage`.
fn game_runs(game: &Game, package: &GameForm, person: usize) -> bool {
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_4071_dca0)(package.address, person) }
}

/// A package of the game that belongs to no quest and has no template, as both would be looked up.
fn load_package(game: &Game, version: u16, data: &[u8]) -> GameForm {
    let form = game.load_form(PACKAGE, version, data);
    // SAFETY: the quest is there, and what the steps belong to, which has the template there.
    unsafe {
        write(form.address, 0x70, 0_usize);
        let steps: usize = form.get(0x30);
        if steps != 0 && matches!(form.get::<i8>(0x24), 18 | 19) {
            write(steps, 0x30, 0_usize);
        }
    }
    form
}

type Times = (i8, i8, i8, i8, i8, i32);

fn times(schedule: &Schedule) -> Times {
    let Schedule { month, day_of_week, date, hour, minute, minutes } = *schedule;
    (month, day_of_week, date, hour, minute, minutes)
}

/// The schedules of the owner's packages, each once, with a record that has it.
fn real_schedules() -> BTreeMap<Times, (Schedule, u16, Vec<u8>)> {
    let mut found = BTreeMap::new();
    each_record(PACKAGE, |record| {
        let data = record.data().unwrap();
        let schedule = read::<Package>(record.version, &data).schedule;
        found.entry(times(&schedule)).or_insert_with(|| (schedule, record.version, data.to_vec()));
    });
    found
}

/// Asks both for every hour of every day of a year, and gives how often the package runs.
fn same_year(game: &Game, schedule: &Schedule, theirs: &GameForm) -> usize {
    let mut ours = Package::default();
    ours.schedule = *schedule;
    let mut count = 0;
    for (day_of_year, (month, day, weekday)) in days().enumerate() {
        for hour in 0..24 {
            // Full hours are where schedules begin and end. The other times are different each day.
            for part in [0.0, (day_of_year % 60) as f32 / 60.0] {
                let now = Moment { month, day, weekday, hour: hour as f32 + part };
                set_time(game, &now);
                let circumstances = Circumstances { now, was_done_today: false, lacks_link: false };
                let runs = can_run(&ours, None, &circumstances, |_| true);
                assert_eq!(runs, game_runs(game, theirs, object(1)), "{schedule:?} {now:?}");
                count += usize::from(runs);
            }
        }
    }
    count
}

#[test]
#[ignore = "needs the game's executable and files"]
fn packages_of_the_game_run_at_the_same_hours() {
    let schedules = real_schedules();
    let game = made_up_world();
    println!("{} schedules", schedules.len());
    let mut sometimes = 0;
    for (schedule, version, data) in schedules.values() {
        let data = without(data, &[b"CTDA", b"CIS1", b"CIS2", SCRIPTS]);
        let theirs = load_package(&game, *version, &data);
        // SAFETY: the flags are there. Here only the time counts.
        unsafe { write(theirs.address, 0x20, 0_u32) };
        let count = same_year(&game, schedule, &theirs);
        sometimes += usize::from((1..365 * 48).contains(&count));
    }
    assert!(sometimes > 50, "only {sometimes} schedules do not always fit");
}

/// The scripts of a record. The game would hand them to its script machine, which does not run here.
const SCRIPTS: &[u8; 4] = b"VMAD";

/// The fields of a record but for some.
fn without(data: &[u8], left_out: &[&[u8; 4]]) -> Vec<u8> {
    let fields = Fields::new(data).map(Result::unwrap).filter(|part| !left_out.contains(&&part.tag.0));
    fields.flat_map(|part| field(&part.tag.0, part.data)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_schedules_mean_the_same() {
    let game = made_up_world();
    let mut random = Random::new(4);
    let mut schedules = Vec::new();
    for day_of_week in -2..=12 {
        schedules.push(Schedule { day_of_week, hour: 21, minute: 30, minutes: 8 * 60, ..ANY_TIME });
        schedules.push(Schedule { day_of_week, hour: 7, minutes: 90, ..ANY_TIME });
    }
    // Only -1 is any hour.
    schedules.extend((-3..=0).map(|hour| Schedule { hour, minutes: 300, ..ANY_TIME }));
    for month in -1..=13 {
        schedules.push(Schedule { month, hour: 23, minutes: 120, ..ANY_TIME });
        schedules.push(Schedule { month, date: 1, hour: 20, minutes: 240, ..ANY_TIME });
        schedules.push(Schedule { month, date: 28 + (month & 3), hour: 20, minutes: 300, ..ANY_TIME });
    }
    schedules.extend((0..40).map(|_| Schedule {
        month: random.integer_between(0, 12) as i8 * random.integer_between(0, 1) as i8,
        day_of_week: random.integer_between(-1, 10) as i8,
        date: random.integer_between(0, 31) as i8 * random.integer_between(0, 1) as i8,
        hour: random.integer_between(-1, 24) as i8,
        minute: random.integer_between(-1, 60) as i8,
        minutes: random.integer_between(-60, 3000),
    }));
    for schedule in &schedules {
        let theirs = load_package(&game, VERSION, &package_data(0, 18, 0, schedule));
        same_year(&game, schedule, &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn schedules_begin_in_the_same_order() {
    let mut schedules: Vec<_> = real_schedules().into_values().map(|(schedule, ..)| schedule).collect();
    // The day before the first would be equal to any day on one side and not on the other. No file has it.
    assert!(schedules.iter().all(|schedule| schedule.date >= 0));
    for (month, date, day_of_week, hour) in combinations([0, 1, 12], [0, 1, 31], [-1, 0, 6], [-1, 0, 23]) {
        schedules.push(Schedule { month, date, day_of_week, hour, ..ANY_TIME });
    }
    let game = made_up_world();
    let theirs: Vec<_> =
        schedules.iter().map(|schedule| load_package(&game, VERSION, &package_data(0, 18, 0, schedule))).collect();
    for (left, left_form) in schedules.iter().zip(&theirs) {
        for (right, right_form) in schedules.iter().zip(&theirs) {
            // SAFETY: the signature of `ComparePackageSchedules`.
            let order = unsafe {
                let compare = game.function::<unsafe extern "win64" fn(usize, usize) -> i32>(0x1_4071_d5b0);
                compare(left_form.address, right_form.address)
            };
            let expected = match order {
                -1 => Ordering::Less,
                0 => Ordering::Equal,
                _ => Ordering::Greater,
            };
            assert_eq!(schedule::by_start(left, right), expected, "{left:?} {right:?}");
        }
    }
}

/// All combinations of four lists.
fn combinations<const N: usize>(a: [i8; N], b: [i8; N], c: [i8; N], d: [i8; N]) -> Vec<(i8, i8, i8, i8)> {
    let mut all = Vec::new();
    for a in a {
        for b in b {
            for c in c {
                all.extend(d.map(|d| (a, b, c, d)));
            }
        }
    }
    all
}

/// A condition about the subject itself whose function, which needs nobody, has to give this number.
fn condition_field(value: f32) -> Vec<u8> {
    /// `GetRandomPercent`
    const FUNCTION: u16 = 77;
    let mut numbers = [0; 32];
    numbers[4..8].copy_from_slice(&value.to_le_bytes());
    numbers[8..10].copy_from_slice(&FUNCTION.to_le_bytes());
    field(b"CTDA", &numbers)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_keep_a_package_from_running() {
    let game = made_up_world();
    let now = Moment { month: 5, day: 4, weekday: Weekday::Friday, hour: 9.5 };
    set_time(&game, &now);
    ANSWER.set(Some(1.0));
    let mut seen = [0; 2];
    let flags = [0, Flags::NEVER.bits(), Flags::ONCE_PER_DAY.bits(), (Flags::NEVER | Flags::ONCE_PER_DAY).bits()];
    // Every other flag, as none of them may count.
    let flags = flags.into_iter().chain((0..32).map(|bit| 1 << bit));
    for flags in flags {
        for (kind, kind_flags) in (0..45).flat_map(|kind| [(kind, 0), (kind, 1 << 6), (kind, !(1 << 6))]) {
            let data = package_data(flags, kind, kind_flags, &ANY_TIME);
            // Of a custom package, the steps say which template it has. Others have no steps in the game.
            let is_custom = matches!(kind, 18 | 19);
            for (own, templates) in [(1.0, 1.0), (1.0, 2.0), (2.0, 1.0)] {
                if templates != 1.0 && !is_custom {
                    continue;
                }
                let data = [&*data, &condition_field(own)].concat();
                let ours = read::<Package>(VERSION, &data);
                // The game changes this kind into another one.
                let kind = Kind::from_number(ours.kind).unwrap();
                let theirs = load_package(&game, VERSION, &data);
                let template_data = [package_data(0, 19, 0, &ANY_TIME), condition_field(templates)].concat();
                let template = read::<Package>(VERSION, &template_data);
                let mut place: Fake = [0; 0x92];
                for is_place_linked in [false, true] {
                    place[1] = if is_place_linked { 6 } else { 3 };
                    // SAFETY: the place is there, and the template in what the game made for custom packages.
                    unsafe {
                        write(theirs.address, 0x38, (&raw const place).expose_provenance());
                        if is_custom {
                            let template = load_package(&game, VERSION, &template_data);
                            write(theirs.get(0x30), 0x30, template.address);
                        }
                    }
                    for (has_link, was_done) in [(false, false), (false, true), (true, false), (true, true)] {
                        HAS_LINK.set(Some(has_link));
                        WAS_DONE.set(was_done);
                        let circumstances = Circumstances {
                            now,
                            was_done_today: was_done,
                            lacks_link: kind.needs_link(is_place_linked, kind_flags) && !has_link,
                        };
                        let template = is_custom.then_some(&template);
                        let runs = can_run(&ours, template, &circumstances, |conditions| {
                            conditions.hold(|condition| condition.value == Value::Number(1.0))
                        });
                        let expected = game_runs(&game, &theirs, object(1));
                        assert_eq!(
                            runs, expected,
                            "{flags:x} {kind:?} {kind_flags:x} {own} {templates} {circumstances:?}"
                        );
                        seen[usize::from(runs)] += 1;
                    }
                }
            }
        }
    }
    println!("{seen:?}");
    assert!(seen.iter().all(|&count| count > 1000));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_packages_are_for_every_day() {
    let game = made_up_world();
    // `BSString`: the text, its length and how much there is room for.
    let mut reason = [0_usize; 2];
    for (kind, interrupt, quest) in (0..45).flat_map(|kind| (-1..9).flat_map(move |it| [(kind, it, 0), (kind, it, 1)]))
    {
        let mut data = package_data(0, kind, 0, &ANY_TIME);
        data[11] = interrupt as u8;
        data.extend(field(b"QNAM", &u32::to_le_bytes(quest)));
        let theirs = load_package(&game, VERSION, &data);
        // SAFETY: the quest is there. The signature is that of `PackageList::GetIsValidPackage`.
        let is_valid = unsafe {
            write(theirs.address, 0x70, object(quest));
            let check: unsafe extern "win64" fn(usize, *mut usize, usize) -> bool = game.function(0x1_4072_5ce0);
            check(theirs.address, reason.as_mut_ptr(), 0)
        };
        let ours = check_everyday(&read::<Package>(VERSION, &data));
        assert_eq!(ours.is_ok(), is_valid, "{kind} {interrupt} {quest}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lists_keep_the_same_packages() {
    // The kind, what it interrupts, and the quest. The numbers of the packages are never divisible by 7.
    let made_up = [(18, 0, 0), (19, 0, 0), (18, 4, 0), (18, 3, 0), (18, 0, 9), (6, 0, 0)];
    let records: Vec<_> = (1_u32..)
        .zip(made_up)
        .map(|(number, (kind, interrupt, quest))| {
            let mut data = package_data(0, kind, 0, &ANY_TIME);
            data[11] = interrupt;
            data.extend(field(b"QNAM", &u32::to_le_bytes(quest)));
            (0x700 * 7 + number, 0, VERSION, data)
        })
        .collect();
    let forms = forms_of(&plugin_of(&BTreeMap::from([(PACKAGE, records.clone())])));

    let game = made_up_world();
    for (number, _, version, data) in &records {
        let package = game.load_form(PACKAGE, *version, data);
        // SAFETY: the number is there.
        unsafe { write(package.address, NUMBER, *number) };
        OBJECTS.with_borrow_mut(|objects| objects.insert(*number, package.address));
    }
    FINDS_FORMS.set(true);
    /// A number that no form has.
    const MISSING: u32 = 7;
    let choices: Vec<_> = records.iter().map(|record| record.0).chain([MISSING]).collect();
    let mut random = Random::new(6);
    let mut lengths = HashSet::new();
    for _ in 0..2000 {
        let list: Vec<_> = (0..random.below(6)).map(|_| choices[random.below(choices.len() as u32) as usize]).collect();
        // The first package, and the rest of the list.
        let mut theirs = [0_usize; 2];
        // SAFETY: the signatures of `PackageList::AddPackage` and `InitItem`, which turns numbers into forms.
        unsafe {
            let add = game.function::<unsafe extern "win64" fn(*mut usize, usize)>(0x1_4072_5410);
            list.iter().for_each(|&number| add(theirs.as_mut_ptr(), number as usize));
            game.function::<unsafe extern "win64" fn(*mut usize, usize)>(0x1_4072_5a00)(theirs.as_mut_ptr(), 0);
        }
        let mut expected = Vec::new();
        let [mut package, mut next] = theirs;
        while package != 0 {
            expected.push(FormId(number_of(package)));
            [package, next] = if next == 0 {
                [0; 2]
            } else {
                // SAFETY: each item has the same two fields, and the last one has no next.
                unsafe { GameForm { address: next }.get(0) }
            };
        }
        let links: Vec<_> = list.iter().map(|&number| Link::new(FormId(number))).collect();
        assert_eq!(everyday(&forms, &links).map(|package| package.id).collect::<Vec<_>>(), expected, "{list:x?}");
        lengths.insert(expected.len());
    }
    assert!(lengths.len() > 3);
}

/// What the game remembers of the package that somebody does, as far as flags are concerned.
fn manner_in_game(manner: Manner, speed: u8) -> [u8; 0x30] {
    let mut theirs = [0; 0x30];
    theirs[0x24..0x28].copy_from_slice(&manner.flags.bits().to_le_bytes());
    theirs[0x28..0x2a].copy_from_slice(&manner.behavior.bits().to_le_bytes());
    theirs[0x2b] = speed;
    theirs
}

#[test]
#[ignore = "needs the game's executable"]
fn steps_and_other_packages_change_the_same_flags() {
    let game = made_up_world();
    let mut random = Random::new(9);
    let mut package = |flags: u32| {
        let mut package = Package::default();
        (package.flags, package.behavior) = (flags, random.number() as u16);
        package.speed = random.below(5) as u8;
        // The place of a package's flags in the game.
        let mut theirs = [0_u8; 0xc8];
        theirs[0x20..0x24].copy_from_slice(&package.flags.to_le_bytes());
        theirs[0x28..0x2a].copy_from_slice(&package.behavior.to_le_bytes());
        theirs[0x26] = package.speed;
        (package, theirs)
    };
    let mut numbers = Random::new(10);
    for _ in 0..20_000 {
        let (ours, mut theirs) = package(numbers.number());
        let mut manner = Manner::from(&ours);

        let mut of_person = [0_u8; 0x30];
        of_person[8..0x10].copy_from_slice(&(&raw const theirs).expose_provenance().to_le_bytes());
        // SAFETY: the signature of `ActorPackage::ResetFlagsFromBasePackage`, which reads the package from there.
        unsafe { game.function::<unsafe extern "win64" fn(*mut u8)>(0x1_40e2_23c0)(of_person.as_mut_ptr()) };
        assert_eq!(of_person[0x24..0x2c], manner_in_game(manner, ours.speed)[0x24..0x2c]);

        let bits = [(); 3].map(|()| numbers.number());
        let changes = FlagChanges {
            set: bits[0],
            unset: bits[1],
            set_behavior: bits[2] as u16,
            unset_behavior: (bits[2] >> 16) as u16,
            speed: numbers.below(5) as u8,
        };
        let mut their_changes = Vec::new();
        their_changes.extend([changes.set, changes.unset].map(u32::to_le_bytes).concat());
        their_changes.extend([changes.set_behavior, changes.unset_behavior].map(u16::to_le_bytes).concat());
        their_changes.extend([changes.speed, 0, 0, 0]);
        manner.change(&changes);
        // SAFETY: the signature of `ActorPackage::ApplyFlagOverrides`.
        unsafe {
            let change = game.function::<unsafe extern "win64" fn(*mut u8, *const u8)>(0x1_40e2_23f0);
            change(of_person.as_mut_ptr(), their_changes.as_ptr());
        }
        let speed = of_person[0x2b];
        assert_eq!(of_person[0x24..0x2c], manner_in_game(manner, speed)[0x24..0x2c]);
        assert_eq!(manner.speed, Speed::from_number(speed));

        let (other, their_other) = package(numbers.number());
        let mut manner = Manner::from(&ours);
        manner.inherit(&Manner::from(&other));
        // SAFETY: the signature of `TESPackage::CopyAllFlags`.
        unsafe {
            let copy = game.function::<unsafe extern "win64" fn(*mut u8, *const u8)>(0x1_4071_79d0);
            copy(theirs.as_mut_ptr(), their_other.as_ptr());
        }
        assert_eq!(theirs[0x20..0x24], manner.flags.bits().to_le_bytes());
        assert_eq!(theirs[0x28..0x2a], manner.behavior.bits().to_le_bytes());
        assert_eq!(Speed::from_number(theirs[0x26]), manner.speed);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn flags_have_the_bits_of_the_game() {
    // The functions of the game that set a flag of a package. The second list clears it instead.
    let set = [
        (0x1_4071_7c70, Flags::UNLOCKS_DOORS_AT_START),
        (0x1_4071_7ca0, Flags::UNLOCKS_DOORS_AT_END),
        (0x1_4071_7cd0, Flags::ONCE_PER_DAY),
        (0x1_4071_7db0, Flags::IS_FROM_SCRIPT),
        (0x1_4071_f9e0, Flags::HAS_SPEED),
        (0x1_4071_f760, Flags::SNEAKS),
        (0x1_4071_f740, Flags::MAY_SWIM),
        (0x1_4071_f720, Flags::MAY_FALL),
        (0x1_4071_f9b0, Flags::IGNORES_COMBAT),
        (0x1_4071_f970, Flags::WEAPON_UNEQUIPPED),
        (0x1_4071_f7d0, Flags::IS_DEFENSIVE),
        (0x1_4071_f7f0, Flags::WEAPON_DRAWN),
        (0x1_4071_f7b0, Flags::CONTINUES_IN_COMBAT),
        (0x1_4071_fa00, Flags::WEARS_SLEEP_OUTFIT),
    ];
    let cleared = [
        (0x1_4071_7d80, Flags::NOT_IN_FURNITURE_WHEN_LOADED),
        (0x1_4071_f780, Flags::NO_COMBAT_ALERT),
        (0x1_4071_f990, Flags::NO_GUARD_WARNING),
    ];
    let behavior = [
        (0x1_4071_f890, Behavior::GREETS_PLAYER),
        (0x1_4071_f910, Behavior::CHATS),
        (0x1_4071_f8f0, Behavior::WATCHES_COMBAT),
        (0x1_4071_f870, Behavior::NOTICES_CORPSES),
        (0x1_4071_f930, Behavior::REACTS_TO_PLAYER),
        (0x1_4071_f850, Behavior::COMPLAINS_ABOUT_FRIENDLY_FIRE),
        (0x1_4071_f810, Behavior::GUARDS_ITS_RADIUS),
        (0x1_4071_f8b0, Behavior::IDLE_CHATTER),
        (0x1_4071_f830, Behavior::AVOIDS_RADIATION),
        (0x1_4071_f950, Behavior::WORLD_INTERACTIONS),
        (0x1_4071_f8d0, Behavior::NO_CHATTER_IN_SCENE),
    ];
    // And those that only say whether a flag is set.
    let asked = [
        (0x1_40de_b8c0, Flags::IS_WAITING),
        (0x1_4071_7cf0, Flags::IS_CREATED),
        (0x1_4071_7dd0, Flags::NEVER),
        (0x1_406c_7e30, Flags::MUST_COMPLETE),
        (0x1_4070_5600, Flags::MUST_REACH_PLACE),
        (0x1_406c_b920, Flags::WAITS_FOR_DIALOGUE),
        (0x1_4071_7c60, Flags::UNLOCKS_DOORS_AT_START),
        (0x1_4071_7c90, Flags::UNLOCKS_DOORS_AT_END),
        (0x1_4071_7cc0, Flags::ONCE_PER_DAY),
        (0x1_4071_7da0, Flags::IS_FROM_SCRIPT),
    ];

    let game = made_up_world();
    let after = |address, value: bool| {
        let mut package = [0_u8; 0xc8];
        // SAFETY: the signature of all of these. They change the flags of a package.
        unsafe { game.function::<unsafe extern "win64" fn(*mut u8, bool)>(address)(package.as_mut_ptr(), value) };
        let flags = Flags::from_bits_retain(u32::from_le_bytes(package[0x20..0x24].try_into().unwrap()));
        (flags, Behavior::from_bits_retain(u16::from_le_bytes([package[0x28], package[0x29]])))
    };
    set.iter().for_each(|&(address, flag)| assert_eq!(after(address, true), (flag, Behavior::empty())));
    cleared.iter().for_each(|&(address, flag)| assert_eq!(after(address, false), (flag, Behavior::empty())));
    behavior.iter().for_each(|&(address, flag)| assert_eq!(after(address, true), (Flags::empty(), flag)));
    for (address, flag) in asked {
        for bit in 0..32 {
            let mut package = [0_u8; 0xc8];
            package[0x20..0x24].copy_from_slice(&u32::to_le_bytes(1 << bit));
            // SAFETY: the signature of all of these.
            let is_set =
                unsafe { game.function::<unsafe extern "win64" fn(*const u8) -> bool>(address)(package.as_ptr()) };
            assert_eq!(is_set, flag.bits() == 1 << bit, "{flag:?} {bit}");
        }
    }
    // The same of `ActorPackage`, for what somebody does besides.
    let asked_of_person = [
        (0x1_40de_b180, Behavior::GREETS_PLAYER),
        (0x1_40de_b1c0, Behavior::CHATS),
        (0x1_40de_b1b0, Behavior::WATCHES_COMBAT),
        (0x1_40de_b170, Behavior::NOTICES_CORPSES),
        (0x1_40de_b1d0, Behavior::REACTS_TO_PLAYER),
        (0x1_40de_b160, Behavior::COMPLAINS_ABOUT_FRIENDLY_FIRE),
        (0x1_40de_b140, Behavior::GUARDS_ITS_RADIUS),
        (0x1_40de_b190, Behavior::IDLE_CHATTER),
        (0x1_40de_b150, Behavior::AVOIDS_RADIATION),
        (0x1_40de_b1e0, Behavior::WORLD_INTERACTIONS),
        (0x1_40de_b1a0, Behavior::NO_CHATTER_IN_SCENE),
    ];
    for (address, flag) in asked_of_person {
        for bit in 0..16 {
            let mut package = [0_u8; 0x30];
            package[0x28..0x2a].copy_from_slice(&u16::to_le_bytes(1 << bit));
            // SAFETY: the signature of all of these.
            let is_set =
                unsafe { game.function::<unsafe extern "win64" fn(*const u8) -> bool>(address)(package.as_ptr()) };
            assert_eq!(is_set, flag.bits() == 1 << bit, "{flag:?} {bit}");
        }
    }
    let mut package = [0_u8; 0x30];
    package[0x24] = 1;
    // SAFETY: the signature of `ActorPackage::GetServicesEnabled`, which has the flags of a person.
    let offers =
        unsafe { game.function::<unsafe extern "win64" fn(*const u8) -> bool>(0x1_40de_b7a0)(package.as_ptr()) };
    assert!(offers && Flags::OFFERS_SERVICES.bits() == 1);
}

/// Frees a part of a package that is not the game's.
unsafe extern "win64" fn free_nothing(_: usize, _: u32) {}

/// What the game takes for an aim of an older package: the kind of the target, and what is in it.
fn aim_in_game(aim: Aim, types: &BTreeMap<Tag, u8>) -> (u8, u64, Option<u8>) {
    /// The number of the made-up reference.
    const THERE: u64 = 2;
    let base = |tag: Option<Tag>| tag.map(|tag| types[&tag]);
    match aim {
        Aim::Reference(Some(tag)) => (0, THERE, base(Some(tag))),
        // A handle of something that is gone.
        Aim::Reference(None) => (0, 7, None),
        Aim::Object(tag) => (1, 0, base(Some(tag))),
        Aim::Kind(kind) => {
            let number = (0..).find(|&number| ObjectKind::from_number(number) == Some(kind)).unwrap();
            (2, number.into(), None)
        }
        Aim::Linked(tag) => (3, 0, base(tag)),
        Aim::Unclear => (4, 1, None),
    }
}

/// The types of forms that the game has numbers for.
fn types_of_game(game: &Game) -> BTreeMap<Tag, u8> {
    const TYPE_OF_TAG: usize = 0x1_4015_37f0;
    let tags = [
        b"ACTI", b"ARMO", b"BOOK", b"CONT", b"DOOR", b"LIGH", b"MISC", b"STAT", b"SCOL", b"MSTT", b"TREE", b"FLOR",
        b"FURN", b"WEAP", b"AMMO", b"NPC_", b"KEYM", b"ALCH", b"IDLM", b"NOTE", b"TERM", b"PROJ",
    ];
    // SAFETY: the signature is that of the original.
    let number = |tag| unsafe { game.function::<unsafe extern "win64" fn(Tag) -> u32>(TYPE_OF_TAG)(tag) };
    tags.into_iter().map(|&tag| (Tag(tag), number(Tag(tag)) as u8)).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn older_packages_lead_to_the_same_actions() {
    /// What the game makes a package that lacks something.
    const TRAVEL: i8 = 6;
    let game = made_up_world();
    let types = types_of_game(&game);
    let of_types = |aim: fn(Tag) -> Aim| types.keys().map(move |&tag| aim(tag));
    let aims: Vec<_> = [Aim::Reference(None), Aim::Linked(None), Aim::Unclear]
        .into_iter()
        .chain(of_types(|tag| Aim::Reference(Some(tag))))
        .chain(of_types(Aim::Object))
        .chain(of_types(|tag| Aim::Linked(Some(tag))))
        .chain(ObjectKind::ALL.map(Aim::Kind))
        .map(Some)
        .chain([None])
        .collect();
    let mut seen = HashSet::new();
    for number in 0..45 {
        let kind = Kind::from_number(number).unwrap();
        for &aim in &aims {
            for (has_radius, has_second_place) in [(false, false), (true, false), (false, true)] {
                let parts = Parts { aim, has_radius, has_second_place };
                let ours = kind.action(&parts);
                let theirs = game.load_form(PACKAGE, VERSION, &package_data(0, 18, 0, &ANY_TIME));
                let [mut place, mut second_place, mut data]: [Fake; 3] = [[0; 0x92]; 3];
                let (reference, base) = (object(2), object(1000));
                place[1] = if has_radius { 10 << 32 } else { 0 };
                // A link counts as a second place.
                second_place[1] = if has_second_place { 6 } else { 2 };
                // It begins with its table of functions, of which the first one frees it.
                let functions = [(free_nothing as *const c_void).expose_provenance()];
                data[0] = (&raw const functions).expose_provenance() as u64;
                data[1] = (&raw const second_place).expose_provenance() as u64;
                // SAFETY: the places are those of the original's types.
                let action: i32 = unsafe {
                    write(theirs.address, 0x24, number);
                    write(theirs.address, 0xc0, -1);
                    write(theirs.address, 0x30, 0_usize);
                    write(reference, BASE, base);
                    if let Some(aim) = aim {
                        let (kind, value, base_type) = aim_in_game(aim, &types);
                        let value = if let Aim::Object(_) = aim { base as u64 } else { value };
                        // From the game's own `new`, as it frees the target of a package that lacks something.
                        let target = game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4000_30d0)(0x18);
                        write(target, 0, [kind.into(), value, 0]);
                        write(base, TYPE, base_type.unwrap_or(0));
                        write(theirs.address, 0x40, target);
                    }
                    write(theirs.address, 0x38, (&raw const place).expose_provenance());
                    write(theirs.address, 0x30, (&raw const data).expose_provenance());
                    let linked = if matches!(aim, Some(Aim::Linked(Some(_)))) { reference } else { 0 };
                    // `TESPackage::CalculateProcedureType`
                    game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4071_c830)(theirs.address, linked);
                    theirs.get(0xc0)
                };
                // SAFETY: the kind is there.
                let their_kind: i8 = unsafe { theirs.get(0x24) };
                if their_kind == number {
                    assert_eq!(ours.map(Action::number), Some(action), "{kind:?} {parts:?}");
                } else {
                    assert_eq!((ours, their_kind, action), (None, TRAVEL, 0), "{kind:?} {parts:?}");
                }
                seen.insert(ours.map(Action::number));
            }
        }
        // SAFETY: the signature of `TESPackage::IsInterruptPackage`, which looks at the kind alone.
        let is_interruption = unsafe {
            let form = game.load_form(PACKAGE, VERSION, &package_data(0, 18, 0, &ANY_TIME));
            write(form.address, 0x24, number);
            game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_4071_c7d0)(form.address)
        };
        assert_eq!(kind.is_interruption(), is_interruption, "{kind:?}");
    }
    println!("{} actions", seen.len());
    assert!(seen.len() > 40);
}

#[test]
#[ignore = "needs the game's executable"]
fn actions_want_the_same_targets() {
    let game = made_up_world();
    let link = Some(Link::new(FormId(0x800)));
    let whos = [
        TargetChoice::Reference(link),
        TargetChoice::Object(link),
        TargetChoice::Kind(3),
        TargetChoice::Linked(link),
        TargetChoice::Alias(1),
        TargetChoice::Interrupt(1),
        TargetChoice::Myself,
        TargetChoice::Keyword(link),
        TargetChoice::Aliases(1),
    ];
    for (number, &action) in (0_i32..).zip(Action::ALL) {
        assert_eq!(Action::from_number(number), Some(action));
        let mut package: Fake = [0; 0x92];
        let address = (&raw mut package).expose_provenance();
        // SAFETY: the signature of `TESPackage::GetShouldReserveTarget`. What people do is there.
        let reserves = unsafe {
            write(address, 0xc0, number);
            game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_4071_d660)(address)
        };
        assert_eq!(action.reserves_target(), reserves, "{action:?}");

        // `TESPackage::GetInitialTargetCount`
        // SAFETY: its signature, and the place of the target.
        let count = |target: usize| unsafe {
            write(address, 0x40, target);
            game.function::<unsafe extern "win64" fn(usize) -> i32>(0x1_4071_c730)(address)
        };
        assert_eq!(action.targets(None), count(0));
        for (kind, who) in (0..).zip(whos) {
            for value in [i32::MIN, -1, 0, 1, 7, i32::MAX] {
                let theirs = [kind, 0, u64::from(value as u32)];
                let expected = count((&raw const theirs).expose_provenance());
                assert_eq!(action.targets(Some(&PackageTarget { who, value })), expected, "{action:?} {who:?} {value}");
            }
        }
    }
}

/// The number, the flags, the version and the fields of a record.
type MadeUpRecord = (u32, u32, u16, Vec<u8>);

/// A plugin with these records, in groups of their own.
fn plugin_of(records: &BTreeMap<Tag, Vec<MadeUpRecord>>) -> Vec<u8> {
    let record = |tag: Tag, id: u32, flags: u32, version: u16, data: &[u8]| {
        let head = [data.len() as u32, flags, id, 0].map(u32::to_le_bytes).concat();
        [&tag.0[..], &head, &version.to_le_bytes(), &[0; 2], data].concat()
    };
    let mut plugin = record(Tag(*b"TES4"), 0, 1, VERSION, &field(b"HEDR", &[0; 12]));
    for (&tag, records) in records {
        let records = records.iter().map(|(id, flags, version, data)| record(tag, *id, *flags, *version, data));
        let records = records.collect::<Vec<_>>().concat();
        plugin.extend(b"GRUP");
        plugin.extend((records.len() as u32 + 24).to_le_bytes());
        plugin.extend(tag.0);
        plugin.extend([0; 12]);
        plugin.extend(records);
    }
    plugin
}

/// The forms of a made-up plugin.
fn forms_of(contents: &[u8]) -> Forms {
    let plugin = Plugin {
        name: "Made up.esm".to_owned(),
        header: plugin::read(contents).unwrap().0,
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    let mut forms = Forms::default();
    forms.load(&plugin, contents, None).unwrap();
    forms
}

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_are_of_the_same_kinds() {
    /// How many records of a type are compared, unless all are.
    const MOST: usize = 400;
    /// The flags of a record that say how it is stored, and that it is gone. The others stay.
    const ABOUT_RECORD: u32 = 1 << 18 | 1 << 14 | 1 << 5;
    let most = if std::env::var_os("F4_ALL_OBJECTS").is_some() { usize::MAX } else { MOST };
    let wanted = [
        b"ACTI", b"ARMO", b"BOOK", b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC", b"STAT", b"SCOL", b"MSTT", b"TREE",
        b"FLOR", b"FURN", b"WEAP", b"AMMO", b"NPC_", b"KEYM", b"ALCH", b"IDLM", b"NOTE", b"TERM", b"SPEL", b"ENCH",
        b"COBJ", b"PROJ",
    ];
    // All are in one plugin with new numbers, as only the record itself counts.
    let (mut records, mut next) = (BTreeMap::new(), 0x800);
    for tag in wanted.map(|&tag| Tag(tag)) {
        let mut found: Vec<MadeUpRecord> = Vec::new();
        each_record(tag, |record| {
            let data = without(&record.data().unwrap(), &[SCRIPTS, b"NVNM"]);
            found.push((0, record.flags & !ABOUT_RECORD, record.version, data));
        });
        let step = found.len().div_ceil(most).max(1);
        let mut found: Vec<_> = found.into_iter().step_by(step).collect();
        // What no or few real ones have: looked at, poisoned food, and spells for everybody.
        let changed: Vec<_> = found.iter().take(40).enumerate().map(|(index, it)| changed(index, tag, it)).collect();
        found.extend(changed);
        for record in &mut found {
            (record.0, next) = (next, next + 1);
        }
        records.insert(tag, found);
    }
    let forms = forms_of(&plugin_of(&records));

    let game = made_up_world();
    let mut seen = BTreeMap::<_, usize>::new();
    for (&tag, records) in &records {
        for (id, flags, version, data) in records {
            let theirs = game.load_form_with(tag, *flags, *version, data);
            // SAFETY: the signatures of `TESPackage::FormMatchesPackageObjectType` and `GetObjectTypeFromForm`.
            let (is_of_kind, best) = unsafe {
                // The record's own flags are not taken over by that function.
                let own: u32 = theirs.get(0x10);
                write(theirs.address, 0x10, own | flags);
                let is_of_kind: unsafe extern "win64" fn(usize, u32) -> bool = game.function(0x1_4071_e0c0);
                let best: unsafe extern "win64" fn(usize) -> u32 = game.function(0x1_4071_e420);
                (move |kind| is_of_kind(theirs.address, kind), best(theirs.address))
            };
            assert_eq!(ObjectKind::of(&forms, FormId(*id)), ObjectKind::from_number(best), "{tag} {id:x}");
            for number in 0..31 {
                let kind = ObjectKind::from_number(number);
                let ours = kind.is_some_and(|kind| kind.has(&forms, FormId(*id)));
                assert_eq!(ours, is_of_kind(number), "{tag} {id:x} {kind:?}");
                if ours {
                    *seen.entry(format!("{:?}", kind.unwrap())).or_default() += 1;
                }
            }
        }
    }
    println!("{seen:?}");
    // There are no shouts, and nothing is "no weapon".
    assert_eq!(seen.len(), ObjectKind::ALL.len() - 2);
}

/// A record with another value where that matters for what kind of object it is.
fn changed(index: usize, tag: Tag, record: &MadeUpRecord) -> MadeUpRecord {
    let (id, mut flags, version, data) = record.clone();
    let mut changed = Vec::new();
    for part in Fields::new(&data).map(Result::unwrap) {
        let mut value = part.data.to_vec();
        match (&tag.0, &part.tag.0) {
            (b"ALCH" | b"INGR", b"ENIT") => {
                value[4..8].copy_from_slice(&[0_u32, 1 << 1, 1 << 17, 1 << 17 | 1 << 1][index % 4].to_le_bytes());
            }
            (b"SPEL", b"SPIT") => value[20..24].copy_from_slice(&(index as u32 % 5).to_le_bytes()),
            (b"FURN" | b"TERM", b"MNAM") => {
                value[..4].copy_from_slice(&((index as u32 % 4) << 30).to_le_bytes());
            }
            _ => {}
        }
        changed.extend(field(&part.tag.0, &value));
    }
    if matches!(&tag.0, b"ACTI" | b"STAT") {
        flags ^= 1 << 10;
    }
    (id, flags, version, changed)
}

/// Where a race has its attacks in the game, if it has some.
const ATTACKS_OF_RACE: usize = 0xa0;

/// The attacks in a `BGSAttackDataMap`: the name of the event as the game keeps it, and the attack.
fn attacks_in_game(map: usize) -> Vec<(usize, GameForm)> {
    let map = GameForm { address: map };
    // SAFETY: the places are those of the table: how many entries it has room for, and where they are. Each has the
    // name, the attack, and the next entry, which is nothing only for one that is not used.
    unsafe {
        let (room, entries): (u32, usize) = (map.get(0x1c), map.get(0x38));
        let entries = (0..room as usize * usize::from(entries != 0)).map(|index| entries + index * 0x18);
        let used = entries.map(|address| GameForm { address }).filter(|entry| entry.get::<usize>(0x10) != 0);
        used.map(|entry| (entry.address, GameForm { address: entry.get(8) })).collect()
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_have_the_same_attacks() {
    /// Races with attacks, and with how many others each is put together.
    const OTHERS: usize = 12;
    let mut records = Vec::new();
    each_record(Race::TAG, |record| {
        let data = record.data().unwrap();
        // Nothing but the attacks.
        let others: Vec<_> = Fields::new(&data).map(|part| part.unwrap().tag.0).collect();
        let others: Vec<_> = others.iter().filter(|tag| !tag.starts_with(b"ATK")).collect();
        let data = without(&data, &others);
        if !data.is_empty() {
            records.push((record.version, data));
        }
    });
    println!("{} races with attacks", records.len());
    let game = made_up_world();
    let (mut replaced, mut added, mut left_out) = (0, 0, 0);
    for (index, (version, data)) in records.iter().enumerate() {
        for (race_version, race_data) in records.iter().cycle().skip(index).take(OTHERS.min(records.len())) {
            let (own, race): (Race, Race) = (read(*version, data), read(*race_version, race_data));
            let (own, race) = (own.attacks, race.attacks);
            let ours = attacks::with_those_of_race(&own, &race);

            let [theirs, their_race] = [(version, data), (race_version, race_data)]
                .map(|(version, data)| game.load_form(Race::TAG, *version, data));
            // SAFETY: the map is there, which has the race for other attacks at 0x40. The signatures are those of
            // `BGSAttackDataMap::InitItem` and `GetBestAttackData`. Without an owner, links stay numbers.
            let (map, best) = unsafe {
                let map: usize = theirs.get(ATTACKS_OF_RACE);
                write(map, 0x40, their_race.address);
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_406a_4140)(map, 0);
                let mut best = 0;
                let choose = game.function::<unsafe extern "win64" fn(usize, *mut usize) -> bool>(0x1_406a_4a90);
                let has_any = choose(map, &raw mut best);
                assert_eq!(has_any, best != 0);
                (map, has_any.then(|| GameForm { address: best }.get::<f32>(0x18)))
            };
            let theirs = attacks_in_game(map);
            assert_eq!(ours.len(), theirs.len());
            for (name, attack) in &theirs {
                // SAFETY: the name is there, and these are the places of `AttackData`.
                let (event, numbers, flags) =
                    unsafe { (game.text(*name), attack.get::<[f32; 2]>(0x18), attack.get::<u32>(0x28)) };
                let found = attacks::find(&ours, &event).unwrap();
                assert_eq!(([found.damage_factor, found.chance], found.flags), (numbers, flags), "{event}");
            }
            assert_eq!(attacks::strongest(&ours).map(|(_, attack)| attack.damage_factor), best);
            let is_own = |event: &str| attacks::find(&own.attacks, event).is_some();
            let kept = ours.iter().filter(|(event, _)| is_own(event)).count();
            (replaced, added) = (replaced + kept, added + ours.len() - kept);
            left_out += own.attacks.len() - kept;
        }
    }
    println!("{replaced} replaced, {added} added, {left_out} left out");
    assert!(replaced > 0 && added > 0 && left_out > 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn events_begin_the_same_attacks() {
    let game = made_up_world();
    let names =
        ["", "m", "melee", "MELEEStart", "mele", "amelee", "syncAttack", "SYNCattackX", "syncAttac", "sync", "attack"];
    for name in names {
        let text = std::ffi::CString::new(name).unwrap();
        // SAFETY: the signatures of `BGSAttackDataMap::CheckAttackEvent` and `BGSAttackDataUtils::IsCombatEvent`.
        let (kind, is_any) = unsafe {
            (
                game.function::<unsafe extern "win64" fn(*const i8) -> i32>(0x1_406a_4bf0)(text.as_ptr()),
                game.function::<unsafe extern "win64" fn(*const i8) -> bool>(0x1_406a_4c60)(text.as_ptr()),
            )
        };
        let ours = attacks::AttackEvent::of(name);
        let number = match ours {
            None => 0,
            Some(attacks::AttackEvent::Strike) => 1,
            Some(attacks::AttackEvent::Paired) => 5,
        };
        assert_eq!((number, ours.is_some()), (kind, is_any), "{name}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn causes_have_the_same_numbers_and_go_into_saves_alike() {
    /// What writes saves, of which zeros mean that it does.
    const SAVE_MANAGER: usize = 0x1_45a7_35c8;
    /// `pSaveLoadGame`, and where it says that causes without a number are not in the list any more.
    const SAVE: usize = 0x1_45a7_3360;
    const STATE: usize = 0x360;
    /// Where an actor is.
    const POSITION: usize = 0xd0;
    /// The list of all causes.
    const LIST: usize = 0x1_45a0_1388;
    let game = made_up_world();
    let save = object(1);
    // SAFETY: the game has pointers there, and reads one number of each here.
    unsafe {
        write(save, STATE, 1_u32 << 1);
        *game.global::<usize>(SAVE) = save;
        *game.global::<usize>(SAVE_MANAGER) = Box::leak(Box::new([0_u64; 0x92])).as_mut_ptr().expose_provenance();
    }

    let mut random = Random::new(3);
    let mut ours = Causes::default();
    let mut theirs = Vec::new();
    // So many that their count does not fit into one byte of a save. Nobody has a number that 7 divides, but for 0.
    for number in (0..90).filter(|&number| present(number) == number) {
        let position = if number == 0 { [0.0; 3] } else { [(); 3].map(|()| random.between(-1e5, 1e5)) };
        let id = ours.add(FormId(number), position);
        // SAFETY: the signatures of the game's `new` and of the constructor of `ActorCause` with an actor.
        let cause = unsafe {
            if number != 0 {
                write(object(number), POSITION, position);
            }
            let cause = game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4000_30d0)(0x18);
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4069_9ae0)(cause, object(number));
            GameForm { address: cause }
        };
        // SAFETY: the number and the place are there.
        let (their_id, their_position): (i32, [f32; 3]) = unsafe { (cause.get(0x10), cause.get(4)) };
        assert_eq!((id, position), (CauseId(their_id), their_position));
        theirs.push(cause);
    }
    let count = theirs.len();

    let data = vec![0_u8; 0x1000];
    let mut buffer = [0_u64; 8];
    buffer[1] = data.as_ptr().expose_provenance() as u64;
    buffer[2] = data.len() as u64;
    // SAFETY: the signature of `ActorCause::SaveActorCausesList`. The buffer has its data, the room, and how much is
    // used.
    unsafe { game.function::<unsafe extern "win64" fn(*mut u64)>(0x1_4069_a0e0)(buffer.as_mut_ptr()) };
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    PartContents::ActorCauses(ours.saved()).write(&mut writer);
    let written = writer.finish();
    assert_eq!(written, data[..(buffer[2] >> 32) as usize]);

    // Both forget everything and take it back from the save.
    ours.revert();
    assert_eq!(ours, Causes::default());
    let saved = PartContents::read(Part::ActorCauses, Reader::new(&written, &numbers, 68)).unwrap();
    let PartContents::ActorCauses(saved) = saved else { panic!("another part") };
    ours = Causes::from(&saved);
    let mut buffer = [0_u64; 8];
    buffer[1] = written.as_ptr().expose_provenance() as u64;
    // SAFETY: the signatures of `ActorCause::RevertActorCausesList` and `LoadActorCausesList`. Then the list has as
    // many causes as before.
    let theirs: Vec<_> = unsafe {
        game.function::<unsafe extern "win64" fn()>(0x1_4069_a420)();
        game.function::<unsafe extern "win64" fn(*mut u64)>(0x1_4069_a1b0)(buffer.as_mut_ptr());
        GameForm { address: LIST }.array::<usize>(0).into_iter().map(|address| GameForm { address }).collect()
    };
    assert_eq!((theirs.len(), buffer[4] >> 32), (count, written.len() as u64));
    for (index, cause) in theirs.iter().enumerate() {
        let id = CauseId(index as i32);
        let ours = ours.get(id).unwrap();
        // SAFETY: the actor, the place and the number are there.
        let expected = unsafe { (FormId(cause.get(0)), cause.get::<[f32; 3]>(4), CauseId(cause.get(0x10))) };
        assert_eq!((ours.actor, ours.origin, ours.id()), expected);
    }

    let is_used = |index: usize| index % 3 != 1;
    for (index, cause) in theirs.iter().enumerate() {
        // SAFETY: how many use it is there.
        unsafe { write(cause.address, 0x14, i32::from(is_used(index))) };
    }
    ours.retain(|CauseId(id)| is_used(id as usize));
    // SAFETY: the signature of `ActorCause::InitLoadActorCausesList`, which does not use its argument.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_4069_a290)(0) };
    for id in -2..count as i32 + 2 {
        // SAFETY: the signature of `ActorCause::GetActorCauseByID`.
        let found = unsafe { game.function::<unsafe extern "win64" fn(i32) -> usize>(0x1_4069_9d50)(id) };
        assert_eq!(ours.get(CauseId(id)).is_some(), found != 0, "{id}");
        if found != 0 {
            assert_eq!(found, theirs[id as usize].address);
        }
    }
}

/// What a function of the game wants to know, by its own table. `data` has its number and its parameters.
struct FunctionData([u64; 3]);

impl FunctionData {
    fn of(condition: &Condition) -> Self {
        let [first, second] = condition.parameters.each_ref().map(|parameter| parameter.number.into());
        Self([condition.function.into(), first, second])
    }

    fn ask(&self, game: &Game, address: usize, place: u32) -> bool {
        // SAFETY: the signature of the functions of `TESParameters` that say what a parameter is.
        unsafe { game.function::<unsafe extern "win64" fn(*const [u64; 3], u32) -> bool>(address)(&self.0, place) }
    }

    fn entry(&self) -> GameForm {
        GameForm { address: FUNCTION_TABLE + self.0[0] as usize * FUNCTION_SIZE }
    }

    /// The numbers of the kinds of its parameters.
    fn kinds(&self) -> Vec<u32> {
        // SAFETY: the table has how many there are, and where they are. Each has its kind at 8.
        unsafe {
            let (count, parameters): (u16, usize) = (self.entry().get(0x22), self.entry().get(0x28));
            (0..count.into()).map(|index: usize| GameForm { address: parameters + index * 0x10 }.get(8)).collect()
        }
    }

    fn signature(&self, game: &Game) -> Option<Signature> {
        // SAFETY: the table has whether it needs somebody, and the function for conditions.
        let (needs_subject, function): (bool, usize) =
            unsafe { (self.entry().get::<u8>(0x20) != 0, self.entry().get(0x40)) };
        if function == 0 {
            return None;
        }
        let kinds = self.kinds();
        let kind = |place: usize| {
            // Of three parameters, the first two are in the first number.
            let place = if kinds.len() > 2 { 2 * place } else { place };
            let &number = kinds.get(place)?;
            let place = place as u32;
            Some(if self.ask(game, 0x1_4072_dd00, place) {
                ParameterKind::Reference
            } else if self.ask(game, 0x1_4072_dca0, place) || number == NUMBER_OF_SCENE {
                ParameterKind::Form
            } else if self.ask(game, 0x1_4072_de10, place) {
                ParameterKind::Text
            } else {
                ParameterKind::Number
            })
        };
        Some(Signature { needs_subject, parameters: [kind(0), kind(1)] })
    }
}

/// The kinds of parameters for a scene, which functions get as the number of a form, and for a kind of magic, which the
/// game looks at more closely than the made-up forms allow.
const NUMBER_OF_SCENE: u32 = 0x43;
const MAGIC_ITEM: u32 = 0xb;

/// The made-up world for our side. It has the same answers as the functions that stand in for those of the game.
struct World<'a> {
    game: &'a Game,
    references: RefCell<References>,
    /// What the camera shows, and the event that goes on.
    camera: Option<u32>,
    event: Option<u32>,
    answer: Option<f32>,
    asked: Option<(u32, u32, [Argued; 2])>,
}

/// What the player points at.
const COMMANDED: u32 = 200;

/// An [`Argument`] with the number of a reference in place of its key.
#[derive(Clone, Debug, PartialEq)]
enum Argued {
    Nothing,
    Reference(u32),
    Form(u32),
    Text(String),
    Number(u32),
}

impl<'a> World<'a> {
    fn new(game: &'a Game) -> Self {
        Self { game, references: RefCell::default(), camera: None, event: None, answer: None, asked: None }
    }

    /// The key of the reference with a number, which is in the world from now on. There is none for 0.
    fn key(&self, number: u32) -> Option<ReferenceKey> {
        let id = FormId(number);
        let reference = if is_actor(number) { Reference::actor(id) } else { Reference::object(id) };
        let mut references = self.references.borrow_mut();
        (number != 0).then(|| references.key(id).unwrap_or_else(|| references.add(reference).unwrap()))
    }

    fn number(&self, key: Option<ReferenceKey>) -> u32 {
        key.map_or(0, |key| self.references.borrow().get(key).unwrap().id().0)
    }
}

impl Surroundings for World<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.key(present(id.0))
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.references.borrow().actor(reference)
    }

    fn linked(&self, reference: ReferenceKey, label: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        self.key(linked(self.number(Some(reference)), label.map_or(0, |label| present(label.id.0))))
    }

    fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(mix(self.number(Some(actor.into())), 1))
    }

    fn killer(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(mix(self.number(Some(actor.into())), 2))
    }

    fn command_target(&self) -> Option<ReferenceKey> {
        self.key(COMMANDED)
    }

    fn camera_subject(&self) -> Option<ReferenceKey> {
        self.key(self.camera?)
    }

    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        self.key(mix(quest.id.0, alias))
    }

    fn event_member(&self, _: &Scope<'_>, member: u32) -> Option<ReferenceKey> {
        self.key(if member.is_multiple_of(5) { 0 } else { mix(self.event?, member) })
    }

    fn target_of_input(
        &self,
        inputs: &Inputs,
        number: u8,
        person: Option<ReferenceKey>,
        _: Option<Link<Quest>>,
    ) -> Option<ReferenceKey> {
        let value = match inputs.get(number) {
            Some(inputs::Value::Reference(target)) => target.value as u32,
            Some(inputs::Value::Objects(_)) => OBJECTS_DISTANCE.to_bits(),
            input => panic!("{input:?} has no target"),
        };
        self.key(mix(self.number(person), value))
    }

    fn global(&self, global: Link<Global>) -> f32 {
        present(global.id.0) as f32 / 8.0
    }

    fn signature(&self, condition: &Condition) -> Option<Signature> {
        FunctionData::of(condition).signature(self.game)
    }

    fn ask(&mut self, _: u16, question: &Question<'_>) -> Option<f32> {
        let argued = question.arguments.map(|argument| match argument {
            Argument::Nothing => Argued::Nothing,
            Argument::Reference(key) => Argued::Reference(self.number(Some(key))),
            Argument::Form(link) => Argued::Form(link.id.0),
            Argument::Text(text) => Argued::Text(text.to_owned()),
            Argument::Number(number) => Argued::Number(number),
        });
        self.asked = Some((self.number(question.subject), self.number(question.target), argued));
        self.answer
    }
}

/// Asks both about conditions of a made-up world.
struct Asker<'a> {
    world: World<'a>,
    /// The inputs of a package, here and in the game.
    inputs: Inputs,
    their_inputs: usize,
}

/// Whom conditions are about, by numbers of the made-up world.
#[derive(Clone, Copy, Debug, Default)]
struct About {
    subject: u32,
    target: u32,
    quest: u32,
    actor: u32,
    has_inputs: bool,
}

/// How far away the objects are that an input of these tests looks for.
const OBJECTS_DISTANCE: f32 = 512.0;

/// `ConditionCheckParams`
type TheirScope = [usize; 13];

impl<'a> Asker<'a> {
    fn new(game: &'a Game) -> Self {
        const PLAYER: usize = 0x1_45aa_4388;
        const COMMAND_TARGET: usize = 0xd28;
        let player = Box::leak(Box::new([0_usize; 0x200])).as_mut_ptr().expose_provenance();
        // SAFETY: the player has what they point at there, and the game has a pointer to them.
        unsafe {
            write(player, COMMAND_TARGET, object(COMMANDED));
            *game.global::<usize>(PLAYER) = player;
        }

        let target = |value: i32| [&[0; 8][..], &value.to_le_bytes()].concat();
        let inputs: [(&str, &[u8; 4], Vec<u8>); 11] = [
            ("Bool", b"CNAM", vec![1]),
            ("Bool", b"CNAM", vec![0]),
            ("Int", b"CNAM", i32::to_le_bytes(-12).to_vec()),
            ("Float", b"CNAM", f32::to_le_bytes(-7.75).to_vec()),
            ("Float", b"CNAM", f32::to_le_bytes(3e9).to_vec()),
            ("Float", b"CNAM", f32::to_le_bytes(f32::NAN).to_vec()),
            ("SingleRef", b"PTDA", target(5)),
            ("SingleRef", b"PTDA", target(-9)),
            ("ObjectList", b"CNAM", OBJECTS_DISTANCE.to_le_bytes().to_vec()),
            ("Location", b"PLDT", vec![0; 16]),
            ("TargetSelector", b"PTDA", target(4)),
        ];
        let mut data = package_data(0, 18, 0, &ANY_TIME);
        data.extend(field(b"PKCU", &[inputs.len() as u32, 0, 0].map(u32::to_le_bytes).concat()));
        for (name, tag, value) in &inputs {
            data.extend(field(b"ANAM", &[name.as_bytes(), &[0]].concat()));
            data.extend(field(tag, value));
        }
        // Their numbers do not follow from their places.
        (0..inputs.len() as u8).for_each(|index| data.extend(field(b"UNAM", &[FIRST_INPUT + index])));
        let ours = Inputs::from(&read::<Package>(VERSION, &data));
        assert_eq!(ours.iter().count(), inputs.len());
        let theirs = load_package(game, VERSION, &data);
        // SAFETY: the inputs are behind the table of functions of what a custom package has.
        let their_inputs = unsafe { theirs.get::<usize>(0x30) } + 8;
        Self { world: World::new(game), inputs: ours, their_inputs }
    }

    fn scope(&self, about: About) -> Scope<'_> {
        let actor = self.world.key(about.actor).map(|key| self.world.actor(key).unwrap());
        Scope {
            subject: self.world.key(about.subject),
            target: self.world.key(about.target),
            quest: FormId(about.quest).link(),
            inputs: about.has_inputs.then_some(Cow::Borrowed(&self.inputs)),
            actor,
            ..Scope::default()
        }
    }

    fn their_scope(&self, about: About, event: &[u32; 2]) -> TheirScope {
        let mut scope = [0; 13];
        scope[0] = object(about.subject);
        scope[1] = object(about.target);
        scope[2] = object(about.quest);
        scope[3] = if self.world.event.is_some() { event.as_ptr().expose_provenance() } else { 0 };
        scope[4] = object(about.actor);
        scope[5] = if about.has_inputs { self.their_inputs } else { 0 };
        scope
    }

    /// Conditions as the game has them when all forms are loaded, and the form that has them.
    fn load(&self, version: u16, data: &[u8]) -> (Conditions, GameForm) {
        /// Where a color has its conditions.
        const CONDITIONS: usize = 0x38;
        let game = self.world.game;
        let ours = read::<ColorForm>(version, data).conditions;
        FINDS_FORMS.set(false);
        let form = game.load_form(ColorForm::TAG, version, data);
        FINDS_FORMS.set(true);
        // SAFETY: the conditions are a list, with the next one first. The signature is that of
        // `TESParameters::InitItem`, which turns numbers into forms where the parameters are some.
        unsafe {
            let mut item: usize = form.get(CONDITIONS);
            for condition in &ours.0 {
                let flags = GameForm { address: item }.get::<u8>(0x30);
                let meaning = if flags & 2 != 0 { 1 } else { u32::from(flags & 8 != 0) * 2 };
                let initialize = game.function::<unsafe extern "win64" fn(usize, usize, u32)>(0x1_4072_d4a0);
                initialize(form.address, item + 0x18, meaning);
                if let Value::Global(global) = condition.value {
                    write(item, 0x8, object(present(global.map_or(0, |global| global.id.0))));
                }
                item = GameForm { address: item }.get(0);
            }
            assert_eq!(item, 0);
        }
        (ours, GameForm { address: form.address + CONDITIONS })
    }

    /// Lets the camera show something or not, for both.
    fn set_camera(&mut self, subject: Option<u32>) {
        const CAMERA: usize = 0x1_458c_eb28;
        thread_local! {
            static CAMERAS: [usize; 2] =
                [(); 2].map(|()| Box::leak(Box::new([0_usize; 0x92])).as_mut_ptr().expose_provenance());
        }
        /// The number of the state in which it follows an event. All others show nothing for conditions.
        const FOLLOWS_EVENT: u32 = 0xc;
        CAMERAS.with(|&[camera, state]| {
            // SAFETY: the camera has its state there, and that has how many hold on to it, its number and what it shows.
            unsafe {
                write(camera, 0x28, state);
                write(state, 0x10, 0x100_u32);
                write(state, 0x20, if subject.is_some() { FOLLOWS_EVENT } else { 3 });
                write(state, 0x1a0, object(COMMANDED + 1));
                *self.world.game.global::<usize>(CAMERA) = camera;
            }
        });
        self.world.camera = subject.map(|_| COMMANDED + 1);
    }

    /// Asks both whether a condition is true, and compares what they ask the function.
    fn same_condition(&mut self, version: u16, data: &[u8], mut about: About, answer: Option<f32>) -> bool {
        let (ours, theirs) = self.load(version, data);
        let [condition] = &*ours.0 else { panic!("not one condition") };
        if condition.subject == Subject::MyKiller && about.subject == 0 {
            // The game crashes if it looks for the killer of nobody.
            about.subject = 1;
        }
        self.world.answer = answer;
        ANSWER.set(answer);
        ASKED.set(None);
        let label = if let Subject::LinkedReference = condition.subject { present(condition.subject_data) } else { 0 };
        if label != 0 && condition.link_keyword.is_some() {
            // SAFETY: a made-up form, which is a label for now.
            unsafe { write(object(label), TYPE, KEYWORD) };
        }
        let event = [self.world.event.unwrap_or(0), 1];
        let mut scope = self.their_scope(about, &event);
        // SAFETY: the signature of `TESCondition::IsTrue`.
        let expected = unsafe {
            let is_true: unsafe extern "win64" fn(usize, *mut TheirScope) -> bool =
                self.world.game.function(0x1_4072_afe0);
            is_true(theirs.address, &raw mut scope)
        };
        if label != 0 {
            // SAFETY: as above.
            unsafe { write(object(label), TYPE, if is_actor(label) { ACTOR } else { OBJECT }) };
        }

        // The scope borrows the inputs, and the world is changed.
        let inputs = self.inputs.clone();
        let scope =
            Scope { inputs: about.has_inputs.then_some(Cow::Borrowed(&inputs)), ..self.scope_without_inputs(about) };
        self.world.asked = None;
        assert_eq!(scope.holds(condition, &mut self.world), expected, "{condition:?} {about:?}");
        match (self.world.asked.take(), ASKED.take()) {
            (None, None) => {}
            (Some(ours), Some(theirs)) => self.same_question(condition, about, ours, theirs),
            (ours, theirs) => panic!("{condition:?} {about:?}: {ours:?} {theirs:?}"),
        }
        expected
    }

    fn scope_without_inputs(&self, about: About) -> Scope<'static> {
        let Scope { subject, target, quest, actor, .. } = self.scope(about);
        Scope { subject, target, quest, actor, ..Scope::default() }
    }

    fn same_question(
        &self,
        condition: &Condition,
        about: About,
        (subject, target, arguments): (u32, u32, [Argued; 2]),
        asked: Asked,
    ) {
        let theirs = (number_of(asked.subject), number_of(asked.target));
        assert_eq!((subject, target), theirs, "{condition:?} {about:?}");
        let function = FunctionData::of(condition);
        let signature = function.signature(self.world.game).unwrap();
        let kinds = function.kinds();
        for (place, (ours, theirs)) in arguments.into_iter().zip(asked.parameters).enumerate() {
            let kind = signature.parameters[place];
            if kind == Some(ParameterKind::Reference)
                && condition.parameters_are == ParametersAre::Aliases
                && about.quest == 0
            {
                // The game leaves the number of the alias, and the function would take it for an address.
                assert_eq!(ours, Argued::Nothing);
                continue;
            }
            let expected = match ours {
                Argued::Nothing if kind.is_none() => continue,
                Argued::Nothing => theirs == 0,
                Argued::Reference(number) => number_of(theirs) == number,
                Argued::Form(number) if kinds[place] == NUMBER_OF_SCENE => theirs == number as usize,
                Argued::Form(number) => number_of(theirs) == present(number),
                Argued::Text(ref text) => {
                    // SAFETY: the game has text there, or nothing at 0.
                    theirs != 0 && unsafe { self.world.game.text(theirs) }.eq_ignore_ascii_case(text)
                }
                Argued::Number(number) => theirs as u32 == number,
            };
            assert!(expected, "parameter {place} is {ours:?} and not {theirs:x}: {condition:?} {about:?}");
        }
    }
}

/// The number of the first input of the made-up package, and how many it has.
const FIRST_INPUT: u8 = 40;
const INPUTS: u32 = 11;
/// Those of them that functions can get as something in the world.
const TARGETS: std::ops::Range<u32> = 6..9;

/// A condition like those in plugins.
#[derive(Clone, Copy, Debug)]
struct MadeUp {
    flags: u8,
    value: u32,
    function: u16,
    parameters: [u32; 2],
    subject: u8,
    reference: u32,
    subject_data: u32,
    /// Which parameters are text. Only these have a field for it, as the game does not skip others.
    are_text: [bool; 2],
}

impl MadeUp {
    /// The flags: joined by "or", aliases, a global, inputs of a package, and swapped.
    const ALIASES: u8 = 1 << 1;
    const GLOBAL: u8 = 1 << 2;
    const INPUTS: u8 = 1 << 3;
    const SWAPPED: u8 = 1 << 4;

    fn new(random: &mut Random, function: u16) -> Self {
        /// The number of the subject for an input of the package.
        const PACKAGE_DATA: u8 = 6;
        let data = FunctionData([function.into(), 0, 0]);
        let kinds = data.kinds();
        let comparison = (random.below(6) as u8) << 5;
        let swapped = Self::SWAPPED * u8::from(random.below(4) == 0);
        let global = Self::GLOBAL * u8::from(random.below(5) == 0);
        // The game takes numbers and text from a package in ways that depend on the memory if functions want something
        // else. No plugin has such conditions.
        let can_have_inputs =
            kinds.len() <= 2 && !kinds.iter().any(|kind| [0, 0x4a, 0x53, NUMBER_OF_SCENE].contains(kind));
        let meaning = match random.below(4) {
            0 => Self::ALIASES,
            1 if can_have_inputs => Self::INPUTS,
            _ => 0,
        };
        let subject = random.below(13) as u8;
        let small = |random: &mut Random| random.below(1000) + 1;
        let input = |random: &mut Random, range: std::ops::Range<u32>| {
            // One more than there are, which finds nothing.
            let place = range.start + random.below(range.len() as u32 + 1);
            u32::from(FIRST_INPUT) + if place == range.end { INPUTS } else { place }
        };
        let (mut parameters, mut are_text) = ([0; 2], [false; 2]);
        for (place, parameter) in parameters.iter_mut().enumerate() {
            let kind = kinds.get(if kinds.len() > 2 { 2 * place } else { place });
            let is_reference = matches!(kind, Some(4 | 6 | 24 | 26));
            are_text[place] = matches!(kind, Some(0 | 0x4a | 0x53));
            *parameter = match (meaning, kind) {
                // Zeros for forms that the game would look at more closely.
                (_, Some(&MAGIC_ITEM)) => 0,
                (Self::INPUTS, _) if is_reference => input(random, TARGETS),
                // Only the lowest byte counts.
                (Self::INPUTS, _) => input(random, 0..INPUTS) | random.below(2) << 8,
                _ => small(random) * u32::from(random.below(5) != 0),
            };
        }
        // A global that is missing counts as 0.
        let value = if global != 0 {
            small(random) * u32::from(random.below(5) != 0)
        } else {
            (random.integer_between(-2, 3) as f32).to_bits()
        };
        let subject_data = match subject {
            PACKAGE_DATA => input(random, TARGETS) | random.below(2) << 8,
            _ if random.below(8) == 0 => u32::MAX,
            _ => small(random),
        };
        let reference = small(random);
        Self {
            flags: comparison | swapped | global | meaning,
            value,
            function,
            parameters,
            subject,
            reference,
            subject_data,
            are_text,
        }
    }

    fn data(&self) -> Vec<u8> {
        let Self { flags, value, function, parameters: [first, second], subject, reference, subject_data, .. } = *self;
        let numbers = [flags.into(), value, function.into(), first, second, subject.into(), reference, subject_data];
        let mut data = field(b"CTDA", &numbers.map(u32::to_le_bytes).concat());
        for (place, tag) in [b"CIS1", b"CIS2"].into_iter().enumerate() {
            if self.are_text[place] {
                data.extend(field(tag, format!("Text{}\0", self.parameters[place]).as_bytes()));
            }
        }
        data
    }
}

/// The functions that conditions can have.
fn functions(game: &Game) -> Vec<u16> {
    let has_signature = |&function: &u16| FunctionData([function.into(), 0, 0]).signature(game).is_some();
    (0..FUNCTIONS as u16).filter(has_signature).collect()
}

fn about(random: &mut Random) -> About {
    let mut some = || present(random.below(900) + 1);
    let (subject, target, quest, actor) = (some(), some(), some(), some());
    let [has_quest, has_actor, has_inputs] = [(); 3].map(|()| random.below(3) != 0);
    About {
        subject,
        target,
        quest: if has_quest { quest } else { 0 },
        actor: if has_actor && is_actor(actor) { actor } else { 0 },
        has_inputs,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_are_asked_the_same() {
    const ROUNDS: usize = 60;
    let game = made_up_world();
    let functions = functions(&game);
    let mut asker = Asker::new(&game);
    let mut random = Random::new(21);
    let mut seen = HashMap::<_, usize>::new();
    for _ in 0..ROUNDS {
        for &function in &functions {
            let condition = MadeUp::new(&mut random, function);
            let about = about(&mut random);
            let camera = (random.below(2) == 0).then_some(1);
            asker.set_camera(camera);
            asker.world.event = (random.below(4) != 0).then(|| random.below(500) + 1);
            let answer = (random.below(10) != 0).then(|| random.integer_between(-2, 3) as f32);
            let is_true = asker.same_condition(VERSION, &condition.data(), about, answer);
            *seen.entry((condition.subject, is_true)).or_default() += 1;
        }
    }
    println!("{} functions, {seen:?}", functions.len());
    assert_eq!(seen.len(), 2 * 13);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn conditions_of_plugins_are_asked_the_same() {
    let mut found = BTreeSet::new();
    for tag in [b"PACK", b"INFO", b"PERK", b"SPEL", b"MGEF", b"IDLE", b"QUST", b"SCEN", b"MUST", b"COBJ", b"TERM"] {
        each_record(Tag(*tag), |record| {
            let data = record.data().unwrap();
            let mut last: Option<Vec<u8>> = None;
            for part in Fields::new(&data).map(Result::unwrap) {
                match &part.tag.0 {
                    b"CTDA" => found.extend(last.replace(field(b"CTDA", part.data)).map(|last| (record.version, last))),
                    tag @ (b"CIS1" | b"CIS2") => last.as_mut().unwrap().extend(field(tag, part.data)),
                    _ => {}
                }
            }
            found.extend(last.map(|last| (record.version, last)));
        });
    }
    let game = made_up_world();
    let functions: HashSet<_> = functions(&game).into_iter().collect();
    let mut asker = Asker::new(&game);
    asker.set_camera(Some(1));
    asker.world.event = Some(77);
    let mut random = Random::new(8);
    let (mut count, mut left_out, mut by_meaning) = (0, 0, HashMap::<_, usize>::new());
    for (version, data) in &found {
        let condition = &read::<ColorForm>(*version, data).conditions.0[0];
        let kinds = FunctionData::of(condition).kinds();
        // The game turns old numbers of actor values into forms itself. The other forms have a class that it looks at.
        let is_special = condition.has_old_actor_values && kinds.contains(&5) || kinds.contains(&MAGIC_ITEM);
        if is_special || !functions.contains(&condition.function) {
            left_out += 1;
            continue;
        }
        *by_meaning.entry(condition.parameters_are).or_default() += 1;
        let mut about = about(&mut random);
        if condition.parameters_are == ParametersAre::PackageData || condition.subject == Subject::PackageData {
            // Their numbers mean inputs of other packages.
            about.has_inputs = false;
        }
        let answer = random.integer_between(-1, 2) as f32;
        asker.same_condition(*version, data, about, Some(answer));
        count += 1;
    }
    println!("{count} conditions, {left_out} left out, {by_meaning:?}");
    assert!(count > 10_000 && left_out * 10 < count);
}

#[test]
#[ignore = "needs the game's executable"]
fn several_conditions_are_joined_the_same_way() {
    let game = made_up_world();
    let functions = functions(&game);
    let mut asker = Asker::new(&game);
    asker.set_camera(None);
    asker.world.answer = Some(1.0);
    ANSWER.set(Some(1.0));
    let mut random = Random::new(5);
    let mut seen = [[0; 2]; 2];
    for _ in 0..4000 {
        let chosen = [(); 4].map(|()| functions[random.below(functions.len() as u32) as usize]);
        let count = random.below(5) as usize;
        let data = chosen[..count].iter().flat_map(|&function| {
            let mut condition = MadeUp::new(&mut random, function);
            // Only about the subject, so that many are true.
            condition.subject = 0;
            condition.flags |= random.below(2) as u8;
            condition.data()
        });
        let data: Vec<_> = data.collect();
        let about = about(&mut random);
        let (ours, theirs) = asker.load(VERSION, &data);
        let left_out = chosen[random.below(4) as usize];
        let mut scope = asker.their_scope(about, &[0; 2]);
        // SAFETY: the signatures of `TESCondition::IsTrue` and `IsTrueForAllButFunction`.
        let expected = unsafe {
            let all: unsafe extern "win64" fn(usize, *mut TheirScope) -> bool = game.function(0x1_4072_afe0);
            let but_for: unsafe extern "win64" fn(usize, *mut TheirScope, u32) -> bool = game.function(0x1_4072_aff0);
            [all(theirs.address, &raw mut scope), but_for(theirs.address, &raw mut scope, left_out.into())]
        };
        let inputs = asker.inputs.clone();
        let scope =
            Scope { inputs: about.has_inputs.then_some(Cow::Borrowed(&inputs)), ..asker.scope_without_inputs(about) };
        let world = &mut asker.world;
        assert_eq!([scope.all_hold(&ours, world), scope.all_hold_but_for(left_out, &ours, world)], expected);
        seen[usize::from(expected[0])][usize::from(expected[1])] += 1;
    }
    println!("{seen:?}");
    assert!(seen[0][0] > 100 && seen[0][1] > 100 && seen[1][1] > 100);
}

#[test]
#[ignore = "needs the game's executable"]
fn three_parameters_and_other_forms_are_kept_the_same_way() {
    let game = made_up_world();
    for number in [0, 1, 0xffff, 0x1_0000, 0x1234_5678, u32::MAX] {
        let mut theirs = [0_u16; 2];
        let [first, second] = &mut theirs;
        // SAFETY: the signature of `TESParameters::SplitParameter`.
        unsafe {
            let split = game.function::<unsafe extern "win64" fn(u32, *mut u16, *mut u16)>(0x1_4072_e040);
            split(number, first, second);
        }
        assert_eq!(halves(number), theirs);
    }

    let mut random = Random::new(2);
    for _ in 0..200 {
        let mut ours = OtherForms::default();
        // Five forms, and how many there are.
        let mut theirs = [0_usize; 13];
        for _ in 0..9 {
            let form = random.below(8) + 1;
            ours.add(FormId(form));
            // SAFETY: the signature of `ConditionCheckParams::AddExtraForm`.
            unsafe {
                let add = game.function::<unsafe extern "win64" fn(*mut usize, usize)>(0x1_4072_a930);
                add(theirs.as_mut_ptr(), object(form));
            }
        }
        let count = theirs[12] as u32 as usize;
        let theirs: Vec<_> = theirs[7..7 + count].iter().map(|&form| FormId(number_of(form))).collect();
        assert_eq!(ours.as_slice(), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn forms_have_the_same_scope() {
    const QUEST: u32 = 0x801;
    const SCENE: u32 = 0x802;
    const TOPIC: u32 = 0x803;
    const ANSWER_TO_TOPIC: u32 = 0x804;
    const WITH_QUEST: u32 = 0x805;
    const WITHOUT_QUEST: u32 = 0x806;
    const OTHER: u32 = 0x807;
    /// The kinds of groups: of a type, of a topic and of a quest.
    const OF_TYPE: u32 = 0;
    const OF_TOPIC: u32 = 7;
    const OF_QUEST: u32 = 10;
    let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
        let head = [data.len() as u32, 0, id, 0].map(u32::to_le_bytes).concat();
        [&tag[..], &head, &VERSION.to_le_bytes(), &[0; 2], data].concat()
    };
    let group = |label: [u8; 4], kind: u32, items: &[&[u8]]| {
        let items = items.concat();
        let head = [&b"GRUP"[..], &(items.len() as u32 + 24).to_le_bytes(), &label, &kind.to_le_bytes(), &[0; 8]];
        [&head.concat()[..], &items].concat()
    };
    let quest = QUEST.to_le_bytes();
    let answers = group(TOPIC.to_le_bytes(), OF_TOPIC, &[&record(b"INFO", ANSWER_TO_TOPIC, &[])]);
    let topic = record(b"DIAL", TOPIC, &field(b"QNAM", &quest));
    let scene = record(b"SCEN", SCENE, &field(b"PNAM", &quest));
    let of_quest = group(quest, OF_QUEST, &[&topic, &answers, &scene]);
    let package = package_data(0, 18, 0, &ANY_TIME);
    let with_quest = [&*package, &field(b"QNAM", &quest)].concat();
    let contents = [
        record(b"TES4", 0, &field(b"HEDR", &[0; 12])),
        group(*b"QUST", OF_TYPE, &[&record(b"QUST", QUEST, &[]), &of_quest]),
        group(
            *b"PACK",
            OF_TYPE,
            &[&record(b"PACK", WITH_QUEST, &with_quest), &record(b"PACK", WITHOUT_QUEST, &package)],
        ),
        group(*b"KYWD", OF_TYPE, &[&record(b"KYWD", OTHER, &[])]),
    ]
    .concat();
    let forms = forms_of(&contents);

    let game = made_up_world();
    for (tag, id, quest) in [
        (b"QUST", QUEST, QUEST),
        (b"SCEN", SCENE, QUEST),
        (b"INFO", ANSWER_TO_TOPIC, QUEST),
        (b"PACK", WITH_QUEST, QUEST),
        (b"PACK", WITHOUT_QUEST, 0),
        (b"KYWD", OTHER, 0),
    ] {
        let form = object(id);
        let steps = object(OTHER + 1);
        let mut scope: TheirScope = [0; 13];
        // SAFETY: the signature of the function that gives the number of a type, and that of
        // `ConditionCheckParams::InitFromForm`. The places are those of the original's types.
        unsafe {
            let number = game.function::<unsafe extern "win64" fn(Tag) -> u32>(0x1_4015_37f0)(Tag(*tag));
            write(form, TYPE, number as u8);
            match tag {
                b"SCEN" => write(form, 0xa8, object(quest)),
                b"INFO" => {
                    write(form, 0x20, object(TOPIC));
                    write(object(TOPIC), 0x40, object(quest));
                }
                b"PACK" => {
                    write(form, 0x24, 18_u8);
                    write(form, 0x30, steps);
                    write(form, 0x70, object(quest));
                }
                _ => {}
            }
            let fill = game.function::<unsafe extern "win64" fn(*mut TheirScope, usize)>(0x1_4072_a820);
            fill(&raw mut scope, form);
        }
        let ours = Scope::of(&forms, FormId(id));
        assert_eq!(ours.quest.map_or(0, |quest| quest.id.0), number_of(scope[2]), "{id:x}");
        assert_eq!(number_of(scope[2]), quest, "{id:x}");
        // The inputs are behind the table of functions of what a custom package has.
        assert_eq!(ours.inputs.is_some(), scope[5] == steps + 8, "{id:x}");
    }
}
