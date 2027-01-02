//! What describes packages, aliases and stories: the same texts as the functions of the game write.
//!
//! The game's functions get objects that have only what they read: a number, a name, and what belongs to them.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};

use f4_ai::packages::{
    describe::{Describer, Names, Whereabouts},
    inputs::Value as Input,
    places::{Area, Nearness},
    rules::kind::Kind,
    targets::found::{Access, Found, FoundObjects},
};
use f4_core::{name::Name, random::Random};
use f4_forms::{
    Any, FormId, Link,
    condition::{Comparison, Condition, Value},
    package::{InputName, Package, PackagePlace, PackageTarget, PlaceChoice, TargetChoice, TopicChoice},
    quest::Quest,
};
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use slotmap::KeyData;

use super::original::{functions, get, make_text, memory, text};

/// A form that is there has one of these numbers, and a name by it.
const FIRST: u32 = 0x0100_0800;
const COUNT: u32 = 8;
const NAMES: [&str; COUNT as usize] =
    ["Sanctuary", "", "DogmeatRef", "100%s", "LinkPatrol", "aVeryLongName_With_Parts", "x", "WorkshopKeyword"];
const QUEST: u32 = 0x0100_0900;
/// The names of the quest's aliases, by their numbers.
const ALIASES: [&str; 3] = ["Companion", "", "Enemies"];

thread_local! {
    /// The forms of the game, by their numbers.
    static FORMS: RefCell<HashMap<u32, usize>> = RefCell::default();
}

/// Where forms have their number, their type, and how many have them.
const NUMBER: usize = 0x14;
const TYPE: usize = 0x1a;
const REFERENCES: usize = 0x28;
/// Where a reference has its cell.
const CELL: usize = 0xb8;

pub fn write<T>(object: usize, place: usize, value: T) {
    // SAFETY: all uses write into memory that the tests made for the field.
    unsafe { ((object + place) as *mut T).write_unaligned(value) };
}

/// Stands in for `GetFormEditorID`.
extern "win64" fn name_of(form: usize) -> usize {
    /// Where the tests keep the name of a made-up form.
    const NAME: usize = 0xc0;
    get(form, NAME)
}

/// A form with a number, a type and a name.
pub fn make_form(number: u32, kind: u8, name: &str) -> usize {
    const NAME: usize = 0xc0;
    /// The place of `GetFormEditorID` in the table of its functions.
    const GET_NAME: usize = 0x1d0;
    let (form, table) = (memory(0x100), memory(0x400));
    write(table, GET_NAME, name_of as *const c_void);
    write(form, 0, table);
    write(form, NUMBER, number);
    write(form, TYPE, kind);
    write(form, REFERENCES, 1_u32);
    let name = std::ffi::CString::new(name).unwrap();
    write(form, NAME, name.into_raw().expose_provenance());
    form
}

fn find(number: u32) -> usize {
    FORMS.with_borrow(|forms| forms.get(&number).copied().unwrap_or(0))
}

/// Stands in for `TESForm::GetFormByNumericID`.
extern "win64" fn find_form(number: u32) -> usize {
    find(number)
}

/// Stands in for the search for a reference by its handle, which is its number here.
unsafe extern "win64" fn find_reference(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: the game passes a handle and room for a pointer.
    unsafe {
        *found = find(*handle);
        if *found != 0 {
            write(*found, REFERENCES, get::<u32>(*found, REFERENCES) + 1);
        }
        *found != 0
    }
}

/// Stands in for `TESQuest::GetAlias`.
extern "win64" fn find_alias(_quest: usize, number: u32) -> usize {
    /// Where an alias has its name.
    const NAME: usize = 8;
    let Some(name) = ALIASES.get(number as usize) else { return 0 };
    let alias = memory(0x20);
    write(alias, NAME, make_text(name));
    alias
}

/// The same names for the port.
struct World;

fn name(number: u32) -> Option<Name> {
    let place = number.checked_sub(FIRST)?;
    NAMES.get(place as usize).map(|name| Name::new(name))
}

/// Every other form is in a cell, if it is taken as a reference.
fn cell_of(number: u32) -> Option<u32> {
    (number % 2 == 1).then(|| FIRST + (number * 3) % COUNT)
}

impl Names for World {
    fn form(&self, form: FormId) -> Option<Name> {
        name(form.0)
    }

    fn reference(&self, reference: FormId) -> Option<Whereabouts> {
        Some(Whereabouts { name: name(reference.0)?, cell: cell_of(reference.0).and_then(name) })
    }

    fn found(&self, reference: ReferenceKey) -> Option<(FormId, Name)> {
        let number = number_of(reference);
        Some((FormId(number), name(number)?))
    }

    fn alias(&self, quest: Link<Quest>, number: u32) -> Option<Name> {
        assert_eq!(quest.id.0, QUEST);
        ALIASES.get(number as usize).map(|name| Name::new(name))
    }

    fn occasion(&self, letters: [u8; 4]) -> Option<&str> {
        (0..OCCASIONS).map(occasion).find_map(|(other, name)| (other == letters).then_some(name))
    }
}

/// A key for the form with a number.
fn key(number: u32) -> ReferenceKey {
    const VERSION: u64 = 1 << 32;
    KeyData::from_ffi(VERSION | u64::from(number)).into()
}

fn number_of(key: ReferenceKey) -> u32 {
    slotmap::Key::data(&key).as_ffi() as u32
}

/// How many of the original's occasions the test uses.
const OCCASIONS: usize = 40;

/// The letters and the name of an occasion, from the game's own table.
fn occasion(number: usize) -> ([u8; 4], &'static str) {
    const TABLE: usize = 0x1_4371_6430;
    const SIZE: usize = 0x28;
    const LETTERS: usize = 0xc;
    let name = get::<usize>(TABLE, number * SIZE);
    // SAFETY: the table has the address of a text that stays.
    let name = unsafe { std::ffi::CStr::from_ptr(ptr::with_exposed_provenance(name)) };
    (get(TABLE, number * SIZE + LETTERS), name.to_str().unwrap())
}

fn prepare(game: &mut Game) {
    // SAFETY: the stand-ins have the signatures of the originals.
    unsafe {
        game.replace(0x1_4000_ac90, find_reference as _);
        game.replace(0x1_4015_2c90, find_form as _);
        game.replace(0x1_405d_98e0, find_alias as _);
    }
    let forms: HashMap<_, _> =
        NAMES.iter().zip(FIRST..).map(|(name, number)| (number, make_form(number, 0, name))).collect();
    for (&number, &form) in &forms {
        write(form, CELL, cell_of(number).map_or(0, |cell| forms[&cell]));
    }
    FORMS.set(forms);
}

/// Calls a function that writes a text about an object, which belongs to another one.
fn described(function: usize, object: usize, parent: usize) -> String {
    let mut written = [0_usize; 2];
    call!(function, object, written.as_mut_ptr(), parent => usize);
    // SAFETY: the game leaves the address of a text there, or nothing.
    if written[0] == 0 {
        String::new()
    } else {
        // SAFETY: the function has just written the address of a text there.
        unsafe { f4_oracle::game::text(ptr::with_exposed_provenance(written[0])) }
    }
}

/// A package with a quest or without one, and three inputs of which two have names.
fn packages() -> Vec<(Option<Package>, Vec<InputName>, usize)> {
    /// The type of packages among the forms, and that of something else.
    const PACKAGE: u8 = 0x52;
    const OTHER: u8 = 0x2a;
    const KIND: usize = 0x24;
    const DATA: usize = 0x30;
    const OWNER: usize = 0x70;

    let input_names = || {
        let named = |input, name: &str| InputName { input, name: Some(name.into()), is_public: true };
        vec![named(0, "Place to Travel"), named(3, "Other")]
    };
    let data = |names: &[InputName]| {
        /// Where the data of a package has the values of inputs, their numbers, and the list of names.
        const VALUES: [usize; 3] = [0x8, 0x10, 0x18];
        const NAMES: usize = 0x28;
        let (data, values, numbers) = (memory(0x40), memory(3 * 8), memory(8));
        for (place, number) in [0_u8, 3, 7].into_iter().enumerate() {
            write(values, place * 8, memory(8));
            write(numbers, place, number);
        }
        write(data, VALUES[0], values);
        write(data, VALUES[1], numbers);
        write(data, VALUES[2], 3_u16);
        let (map, list) = (memory(0x20), memory(0x10 * names.len()));
        for (place, name) in names.iter().enumerate() {
            write(list, place * 0x10, make_text(name.name.as_deref().unwrap()));
            write(list, place * 0x10 + 8, name.input);
        }
        write(map, 0x8, list);
        write(map, 0x18, names.len() as u32);
        write(data, NAMES, map);
        data
    };
    let quest = make_form(QUEST, 0, "MQ101");
    let mut packages = vec![(None, Vec::new(), 0), (None, Vec::new(), make_form(1, OTHER, ""))];
    for kind in [Kind::Travel, Kind::Custom, Kind::Template, Kind::Activate] {
        for has_quest in [false, true] {
            let names = input_names();
            let theirs = make_form(2, PACKAGE, "ThePackage");
            write(theirs, KIND, kind.number());
            write(theirs, DATA, data(&names));
            write(theirs, OWNER, if has_quest { quest } else { 0 });
            let quest = has_quest.then(|| Link::new(FormId(QUEST)));
            let mut ours = Package::default();
            (ours.kind, ours.quest) = (kind.number(), quest);
            packages.push((Some(ours), names, theirs));
        }
    }
    packages
}

/// A form that is there, that is not, or none.
fn link(random: &mut Random) -> Option<Link<Any>> {
    (random.below(5) != 0).then(|| Link::new(FormId(FIRST + random.below(COUNT))))
}

fn form(link: Option<Link<Any>>) -> usize {
    link.map_or(0, |link| find(link.id.0))
}

/// Any place, and the same as a `PackageLocation`.
fn place(random: &mut Random) -> (PackagePlace, usize) {
    let (link, number) = (link(random), random.below(5));
    let choices = [
        PlaceChoice::Reference(link),
        PlaceChoice::Cell(link),
        PlaceChoice::Here,
        PlaceChoice::Start,
        PlaceChoice::Object(link),
        PlaceChoice::Kind(number),
        PlaceChoice::Linked(link),
        PlaceChoice::First,
        PlaceChoice::Alias(number),
        PlaceChoice::PlaceAlias(number),
        PlaceChoice::Interrupt(number),
        PlaceChoice::Input([0, 3, 7, 9, 255][number as usize]),
        PlaceChoice::Myself,
        PlaceChoice::StartCell,
        PlaceChoice::Aliases(number),
        PlaceChoice::Nowhere,
    ];
    let kind = random.below(16) as usize;
    let place = PackagePlace {
        at: choices[kind],
        radius: [0, 1, 512, u32::MAX][random.below(4) as usize],
        place_in_collection: [0, 7, u32::MAX][random.below(3) as usize],
    };
    let value = match place.at {
        PlaceChoice::Reference(link) => link.map_or(0, |link| link.id.0 as usize),
        PlaceChoice::Cell(link) | PlaceChoice::Object(link) | PlaceChoice::Linked(link) => form(link),
        PlaceChoice::Input(number) => number.into(),
        _ => number as usize,
    };
    let theirs = memory(0x20);
    write(theirs, 0x8, if kind == 15 { -1 } else { kind as i8 });
    write(theirs, 0xc, place.radius);
    write(theirs, 0x10, place.place_in_collection);
    write(theirs, 0x18, value);
    (place, theirs)
}

/// Anybody or anything, and the same as a `PackageTarget`.
fn target(random: &mut Random) -> (PackageTarget, usize) {
    let (link, number) = (link(random), random.below(5));
    let choices = [
        TargetChoice::Reference(link),
        TargetChoice::Object(link),
        TargetChoice::Kind(random.below(36)),
        TargetChoice::Linked(link),
        TargetChoice::Alias(number),
        TargetChoice::Interrupt(random.below(8)),
        TargetChoice::Myself,
        TargetChoice::Keyword(link),
        TargetChoice::Aliases(number),
        TargetChoice::Nobody,
    ];
    let kind = random.below(10) as usize;
    let who = choices[kind];
    let target = PackageTarget { who, value: [0, 1, 250, -1, i32::MIN][random.below(5) as usize] };
    let value = match who {
        TargetChoice::Reference(link) => link.map_or(0, |link| link.id.0 as usize),
        TargetChoice::Object(link) | TargetChoice::Linked(link) | TargetChoice::Keyword(link) => form(link),
        TargetChoice::Kind(number) | TargetChoice::Interrupt(number) => number as usize,
        _ => number as usize,
    };
    let theirs = memory(0x18);
    write(theirs, 0, if kind == 9 { u8::MAX } else { kind as u8 });
    write(theirs, 0x8, value);
    write(theirs, 0x10, target.value);
    (target, theirs)
}

/// The original writes what a place is that has to do with why a package interrupts others, and then writes over it as if
/// its number were that of an input. Here it is right.
fn place_as_original(describer: &Describer<'_, World>, place: &PackagePlace) -> String {
    if let PlaceChoice::Interrupt(subject) = place.at {
        let right =
            ["Spectator: Threat Ref", "ObserveDead: Dead Ref", "GuardWarn: Guarded Ref", "GuardWarn: Trespasser Ref"];
        assert_eq!(describer.place(place), *right.get(subject as usize).unwrap_or(&"Combat: Target Ref"));
        return describer.place(&PackagePlace { at: PlaceChoice::Input(subject as u8), ..*place });
    }
    describer.place(place)
}

#[test]
#[ignore = "needs the game's executable"]
fn places_and_targets_have_the_same_text() {
    /// `PackageLocation::GetDescription` and `PackageTarget::GetDescription`.
    const PLACE: usize = 0x1_4072_7d70;
    const TARGET: usize = 0x1_4072_9bc0;
    /// Those of inputs that are places, references or targets, which have them at this place.
    const INPUTS: [usize; 3] = [0x1_406a_9cd0, 0x1_406b_1720, 0x1_406a_a230];
    const VALUE: usize = 0x10;

    let mut game = game();
    prepare(&mut game);
    let packages = packages();
    let mut random = Random::new(5);
    let mut texts = HashMap::new();
    for _ in 0..20_000 {
        let (package, names, parent) = &packages[random.below(packages.len() as u32) as usize];
        let describer = Describer::new(&World, package.as_ref(), names);
        let ((place, their_place), (target, their_target)) = (place(&mut random), target(&mut random));
        let input = memory(0x18);
        for (ours, function, theirs, by_input, value) in [
            (place_as_original(&describer, &place), PLACE, their_place, INPUTS[0], Input::Place(place)),
            (describer.target(&target), TARGET, their_target, INPUTS[1], Input::Reference(target)),
            (describer.target(&target), TARGET, their_target, INPUTS[2], Input::Target(target)),
        ] {
            assert_eq!(ours, described(function, theirs, *parent), "{value:?} of {package:?}");
            write(input, VALUE, theirs);
            if !matches!(value, Input::Place(PackagePlace { at: PlaceChoice::Interrupt(_), .. })) {
                assert_eq!(describer.value(&value), described(by_input, input, *parent));
            }
            *texts.entry(ours).or_insert(0) += 1;
        }
    }
    println!("{} texts", texts.len());
    assert!(texts.len() > 400);
}

/// Inputs with plain values, topics, lists of objects and areas.
#[test]
#[ignore = "needs the game's executable"]
fn values_have_the_same_text() {
    const BOOL: usize = 0x1_406a_94f0;
    const FLOAT: usize = 0x1_406a_97b0;
    const INT: usize = 0x1_406a_9870;
    const TOPIC: usize = 0x1_406b_25a0;
    const OBJECTS: usize = 0x1_406a_ef50;

    let mut game = game();
    prepare(&mut game);
    let describer = Describer::new(&World, None, &[]);
    let same =
        |value: &Input, function, input| assert_eq!(describer.value(value), described(function, input, 0), "{value:?}");
    for yes in [false, true] {
        let input = memory(0x18);
        // The lowest bit is something else.
        write(input, 0x8, u8::from(yes) << 1 | 1);
        same(&Input::Bool(yes), BOOL, input);
    }
    let mut random = Random::new(6);
    for _ in 0..3_000 {
        let input = memory(0x18);
        let number = random.below(u32::MAX) >> random.below(32);
        write(input, 0x10, number);
        same(&Input::Int(number.cast_signed()), INT, input);
        let number = f32::from_bits(random.below(0x7f00_0000)) * if random.below(2) == 0 { 1.0 } else { -1.0 };
        write(input, 0x10, number);
        same(&Input::Float(number), FLOAT, input);
    }
    for number in 0..COUNT + 2 {
        let input = memory(0x18);
        write(input, 0x14, FIRST + number);
        same(&Input::Topic(TopicChoice::Topic(Some(Link::new(FormId(FIRST + number))))), TOPIC, input);
    }
    for number in 0..OCCASIONS {
        let input = memory(0x18);
        write(input, 0x10, 1_u32);
        write(input, 0x14, number as u32);
        same(&Input::Topic(TopicChoice::Occasion(occasion(number).0)), TOPIC, input);
    }
    for _ in 0..300 {
        /// How large an object in a list is, and where it has its reference.
        const SIZE: usize = 0x30;
        const REFERENCE: usize = 0x10;
        let radius = random.between(0.0, 2_000.0);
        let mut list = FoundObjects::new(radius);
        for _ in 0..random.below(4) {
            let reference = key(FIRST + random.below(COUNT + 2));
            let distance = random.between(0.0, 100.0);
            let found = Found { reference, item: None, count: 1, access: Access::Own, distance, radius };
            list.add(found, &Nearness::default());
        }
        let (input, items) = (memory(0x38), memory(SIZE * 4));
        for (place, object) in list.objects().iter().enumerate() {
            write(items, place * SIZE + REFERENCE, number_of(object.reference));
        }
        write(input, 0x18, items);
        write(input, 0x28, list.objects().len() as u32);
        write(input, 0x30, list.radius());
        same(&Input::Objects(list), OBJECTS, input);
    }
}

/// The names of areas are those of the original's classes.
#[test]
#[ignore = "needs the game's executable"]
fn areas_have_the_same_text() {
    const DESCRIBE: usize = 0x1_406a_a180;
    /// What gives the name of the class, for a cell, a fixed position and a reference.
    const CLASSES: [usize; 3] = [0x1_4000_7c20, 0x1_4000_88b0, 0x1_4000_c480];
    /// Where the table of an area has it.
    const GET_CLASS: usize = 0xb8 / 8;

    /// `BGSPackageProcedureSDM::InitSDM`, which gives the classes their names.
    const NAME_CLASSES: usize = 0x1_406b_2eb0;
    let _game = game();
    call!(NAME_CLASSES => usize);
    let fixed = f4_ai::packages::places::Fixed {
        position: glam::Vec3::ZERO,
        space: None,
        radius: 1.0,
        heading: None,
        prefers_soft_path: false,
    };
    let around = f4_ai::packages::places::Around {
        reference: key(FIRST),
        radius: 1.0,
        height: 1.0,
        angle_tolerance: 1.0,
        prefers_soft_path: false,
    };
    let cell = Area::Cell { cell: Link::new(FormId(FIRST)), entrance: glam::Vec3::ZERO };
    for (area, class) in [cell, Area::Fixed(fixed), Area::Around(around)].into_iter().zip(CLASSES) {
        let (input, theirs) = (memory(0x10), memory(0x10));
        write(theirs, 0, functions(&[(GET_CLASS, class as *const c_void)]));
        write(input, 0x8, theirs);
        let ours = Describer::new(&World, None, &[]).value(&Input::Area(area));
        assert_eq!(ours, described(DESCRIBE, input, 0));
    }
    // A trigger cannot be made here. Its class says the same.
    let class = call!(0x1_4000_b070, 0 => usize);
    assert_eq!(text(class as *const usize), "Prim");
}

/// A new condition, and one that gets each function there is, also by the numbers that scripts of the console have.
#[test]
#[ignore = "needs the game's executable"]
fn new_conditions_get_the_same_suggestions() {
    /// The constructor of `TESConditionItem`, and `SetFunction`.
    const MAKE: usize = 0x1_4072_bd10;
    const ASK: usize = 0x1_4072_c140;
    /// Whether the value of an item is a global variable, in the flags at the end.
    const FLAGS: usize = 0x30;
    const IS_GLOBAL: u8 = 4;

    let _game = game();
    let same = |ours: &Condition, theirs: usize| {
        let flags = get::<u8>(theirs, FLAGS);
        let comparisons = [
            Comparison::Equal,
            Comparison::NotEqual,
            Comparison::Greater,
            Comparison::GreaterOrEqual,
            Comparison::Less,
            Comparison::LessOrEqual,
        ];
        let Value::Number(value) = ours.value else { panic!("the tests have no global variables here") };
        assert_eq!(ours.function, get::<u16>(theirs, 0x18));
        assert_eq!(ours.comparison, comparisons[usize::from(flags >> 5)], "{}", ours.function);
        assert_eq!(value.to_bits(), get::<u32>(theirs, 0x8), "{}", ours.function);
        let parameters = [0x20, 0x28].map(|place| get::<usize>(theirs, place) as u32);
        assert_eq!(ours.parameters.each_ref().map(|parameter| parameter.number), parameters, "{}", ours.function);
        assert_eq!(ours.subject_data, get::<u32>(theirs, 0x14));
    };
    let make = || {
        let item = memory(0x38);
        call!(MAKE, item => usize);
        item
    };
    same(&Condition::default(), make());
    for function in (0..0x400).chain(0xff0..0x1400).chain([u16::MAX]) {
        let (mut ours, theirs) = (Condition::default(), make());
        // Something that stays if nothing is suggested.
        (ours.comparison, ours.value) = (Comparison::LessOrEqual, Value::Number(7.5));
        ours.parameters[1].number = 9;
        write(theirs, FLAGS, 5_u8 << 5);
        write(theirs, 0x8, 7.5_f32);
        write(theirs, 0x28, 9_usize);
        ours.ask(function);
        call!(ASK, theirs, function => usize);
        same(&ours, theirs);
        // With a global variable, the value stays.
        let theirs = make();
        write(theirs, FLAGS, IS_GLOBAL);
        write(theirs, 0x8, 7.5_f32);
        call!(ASK, theirs, function => usize);
        assert_eq!(get::<f32>(theirs, 0x8).to_bits(), 7.5_f32.to_bits());
    }
}
