//! The inputs of a package, as its procedures ask for them.

use std::cell::{Cell, RefCell};

use f4_ai::packages::{
    inputs::{Inputs, Value},
    places::{Finder, Nearness},
};
use f4_forms::{
    Link,
    package::{PackageTarget, TargetChoice},
    quest::Quest,
};

use super::{StandIns, areas, handle};
use crate::{
    forms,
    memory::{Address, class, get, object, put, stop},
    scene::{ME, Scene, key, number, scene},
};

/// The part of an input that procedures get is behind the beginning of the object.
const PART: usize = 8;
/// Where a procedure has its inputs, or only their numbers.
const INPUTS: usize = 8;
const HAS_INPUTS: usize = 0x20;
/// The place of an input with these values, seen from the part.
const SWITCH: usize = 8;
const NUMBER: usize = 0x10;

thread_local! {
    static OURS: RefCell<Inputs> = RefCell::default();
    static QUEST: Cell<Option<Link<Quest>>> = const { Cell::new(None) };
    /// What the game gets of an input: its first part, and the other.
    static CLASSES: [Address; 2] = [
        class("the first part of an input", &[(0x8, area as _),
            (0x10, place as _), (0x20, target as _), (0x40, has_more as _), (0x48, go_on as _), (0x58, list as _)]),
        class("an input", &[(0x28, is_valid as _)]),
    ];
    static ITEM_CLASS: Address = class("an entry", &[(0x20, target_of_item as _)]);
}

/// Lets a package have these inputs.
pub fn set(inputs: Inputs, quest: Option<Link<Quest>>) {
    OURS.set(inputs);
    QUEST.set(quest);
}

/// Asks the inputs about something that depends on the person and the world.
fn with<R>(answer: impl FnOnce(&Inputs, &Finder<'_, Scene>) -> R) -> R {
    let (scene, nearness) = (scene(), Nearness::default());
    let finder = Finder { person: key(ME), quest: QUEST.get(), inputs: &|_| None, world: &*scene, nearness: &nearness };
    OURS.with_borrow(|inputs| answer(inputs, &finder))
}

/// Where the number of an input is in an object for it.
const INPUT: usize = 0x80;

/// An object for an input, seen from its second part.
fn build(input: u8) -> Address {
    let object = object(0xa0);
    let [first, second] = CLASSES.with(|&it| it);
    put(object, 0, first);
    let part = object + PART;
    put(part, 0, second);
    put(part, INPUT, input);
    with(|inputs, finder| match inputs.get(input) {
        Some(&Value::Bool(value)) => put(part, SWITCH, u8::from(value) << 1),
        Some(&Value::Int(value)) => put(part, NUMBER, value),
        Some(&Value::Float(value)) => put(part, NUMBER, value),
        Some(Value::Target(target)) => put(part, NUMBER, build_target(target)),
        Some(Value::Reference(target)) => {
            build_list(object, &[finder.target(target).map(number)], false);
        }
        Some(Value::Objects(objects)) => {
            let found: Vec<_> = objects.objects().iter().map(|found| Some(number(found.reference))).collect();
            build_list(object, &found, true);
        }
        Some(Value::Place(_) | Value::Area(_) | Value::Topic(_)) | None => {}
    });
    part
}

/// Where an input has the list of what it stands for, and how large each entry is.
const LIST: usize = 0x18;
const FIRST: usize = LIST + 0x20;
const COUNT: usize = LIST + 0x30;
const ITEM: usize = 0x30;

fn build_list(input: Address, targets: &[Option<usize>], is_list: bool) {
    let items = object(ITEM * (targets.len() + 1)) + ITEM;
    for (place, &target) in targets.iter().enumerate() {
        put(items, place * ITEM, ITEM_CLASS.with(|&it| it));
        put(items, place * ITEM + 8, handle(target));
    }
    // The game finds its list through another object.
    let holder = object(0x10);
    put(holder, 0, input + LIST);
    put(input, 0x10, if is_list { holder } else { 0 });
    put(input, FIRST, items);
    put(input, COUNT, targets.len() as u32);
}

/// A `PackageTarget`.
pub fn build_target(target: &PackageTarget) -> Address {
    let form = |link: Option<Link<f4_forms::Any>>| link.map_or(0, |link| forms::object_of(link.id) as u64);
    let reference = |link: Option<Link<f4_forms::Any>>| handle(link.and_then(|link| scene().stands_for(link.id)));
    let (kind, value): (u8, u64) = match target.who {
        TargetChoice::Reference(link) => (0, reference(link).into()),
        TargetChoice::Object(link) => (1, form(link)),
        TargetChoice::Kind(number) => (2, number.into()),
        TargetChoice::Linked(link) => (3, form(link)),
        TargetChoice::Alias(number) => (4, number.into()),
        TargetChoice::Interrupt(number) => (5, number.into()),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Keyword(link) => (7, form(link)),
        TargetChoice::Aliases(number) => (8, number.into()),
        TargetChoice::Nobody => (u8::MAX, 0),
    };
    let object = object(0x20);
    put(object, 0, kind);
    put(object, 8, value);
    put(object, 0x10, target.value);
    object
}

/// Stands for `BGSPackageDataList::GetByUID`.
unsafe extern "win64" fn find(_: Address, input: u8) -> Address {
    if with(|inputs, _| inputs.get(input).is_some()) { build(input) } else { 0 }
}

unsafe extern "win64" fn is_valid(part: Address, _: Address) -> bool {
    with(|inputs, finder| inputs.stands_for_something(get(part, INPUT), finder))
}

/// Gives what a package gets that is about the same place.
unsafe extern "win64" fn place(input: Address) -> Address {
    input
}

/// The number of the input that [`place`] gave.
pub fn number_of_place(place: Address) -> u8 {
    get(place + PART, INPUT)
}

/// Gives a new area for an input.
unsafe extern "win64" fn area(input: Address, _: Address) -> Address {
    let number = get(input + PART, INPUT);
    with(|inputs, finder| inputs.area(number, finder)).map_or(0, |area| areas::build(area, Some(number)))
}

/// Stands for `BGSProcedureBase::AllocateLocation`.
unsafe extern "win64" fn find_area(procedure: Address, _: Address, place: u32, found: *mut Address) -> Address {
    let given: Address = get(get(procedure, INPUTS), place as usize * 8);
    if get::<bool>(procedure, HAS_INPUTS) {
        stop(format_args!("a procedure has inputs of its own"));
    }
    let number = given as u8;
    let area = with(|inputs, finder| inputs.area(number, finder));
    // SAFETY: the game passes the place of the area.
    unsafe { found.write(area.map_or(0, |area| areas::build(area, Some(number)))) };
    if area.is_some() { build(number) - PART } else { 0 }
}

unsafe extern "win64" fn target(input: Address, found: *mut u32, _: Address) -> *mut u32 {
    let (items, count): (Address, u32) = (get(input, FIRST), get(input, COUNT));
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(if count == 0 { 0 } else { get(items, 8) }) };
    found
}

unsafe extern "win64" fn has_more(input: Address) -> bool {
    get::<Address>(input, 0x10) != 0 && get::<u32>(input, COUNT) != 0
}

/// Goes on to the next of several objects. The others only stand for one thing, and go on to nothing.
unsafe extern "win64" fn go_on(input: Address) {
    let count: u32 = get(input, COUNT);
    if get::<Address>(input, 0x10) != 0 && count > 0 {
        put(input, FIRST, get::<Address>(input, FIRST) + ITEM);
        put(input, COUNT, count - 1);
        OURS.with_borrow_mut(|inputs| {
            inputs.objects_mut(get(input + PART, INPUT)).expect("a list").drop_first();
        });
    }
}

unsafe extern "win64" fn list(input: Address) -> Address {
    get(input, 0x10)
}

unsafe extern "win64" fn target_of_item(item: Address, found: *mut u32, _: Address) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(get(item, 8)) };
    found
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[(0x1_406a_7120, find as _), (0x1_406c_0780, find_area as _)];
