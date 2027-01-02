//! The inputs of packages: the game gives somebody the same ones, finds the same things with them, and saves the same
//! bytes.
//!
//! The game makes all its objects itself. Aliases and the sizes of things are answered by rules that both sides share.

use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_ai::packages::{
    inputs::{
        Inputs, Subject, Value, always_rechecks, is_current, kept,
        made::{Flight, Following, Made, flee, follow_escort, keep_an_eye_on, wait_for_dialogue, warn_to_leave},
        older::{Details, Older, Shoot, Talk, Trigger},
    },
    places::{Area, Finder, Kind as ThingKind, Nearness, Presence, Space, Spot, Surroundings},
    rules::{flags::Flags, kind::Kind},
    targets::found::{Access, Found, FoundObjects},
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Item, Items, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Link,
    cell::Cell,
    condition::CountedConditions,
    dialogue::Topic,
    equipment::Weapon,
    item::MiscItem,
    keyword::Keyword,
    load_order::{Plugin, Slot},
    package::{
        InputValue, Package, PackagePlace, PackageTarget, PlaceChoice, ProcedureName, Step, StepKind, StepOrder,
        TargetChoice, TopicChoice,
    },
    person::Person,
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
    record::Origin,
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
use proptest::prelude::*;

/// Where an object of the game is, or 0.
type Object = usize;

/// The forms that the game finds by number.
static KNOWN: Mutex<Option<HashMap<u32, Object>>> = Mutex::new(None);
/// The references among them, by how the game holds on to them.
static HANDLES: Mutex<Option<HashMap<u32, FormId>>> = Mutex::new(None);
/// The list of numbers in a save.
static SAVED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// What the package is that somebody has in the game, and its inputs.
static RUNNING: Mutex<[Object; 2]> = Mutex::new([0; 2]);

fn lock<T>(what: &'static Mutex<T>) -> MutexGuard<'static, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read numbers and addresses of objects that the game made.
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

/// Gives a form for every number. What is not there yet has nothing but its number.
extern "win64" fn find_form(id: u32) -> Object {
    if id == 0 {
        return 0;
    }
    *lock(&KNOWN).get_or_insert_default().entry(id).or_insert_with(|| {
        let form = room(0x40);
        write(form, 0x14, id);
        form
    })
}

fn id_of(form: Object) -> FormId {
    if form == 0 { FormId(0) } else { FormId(read(form, 0x14)) }
}

extern "win64" fn add_change(_: Object, _: u32) -> bool {
    true
}

fn size(reference: FormId) -> f32 {
    (reference.0 % 7) as f32 * 11.5
}

extern "win64" fn size_of_reference(reference: Object) -> f32 {
    size(id_of(reference))
}

extern "win64" fn never(_: Object) -> bool {
    false
}

/// An alias for something that is gone.
const GONE: u32 = 3;
/// What the game holds on to for it.
const GONE_HANDLE: u32 = 0x7_0000;

/// The thing that an alias stands for, if it stands for one.
fn aliased(alias: u32, index: u32) -> Option<FormId> {
    (alias < 3 && index < 3).then(|| FormId(0x800 + (alias + index) % 6))
}

fn handle_of(id: FormId) -> u32 {
    let handles = lock(&HANDLES);
    handles.iter().flatten().find_map(|(&handle, &other)| (other == id).then_some(handle)).unwrap_or(0)
}

extern "win64" fn alias(_: Object, handle: &mut u32, alias: u32) -> &mut u32 {
    *handle = if alias == GONE { GONE_HANDLE } else { aliased(alias, 0).map_or(0, handle_of) };
    handle
}

extern "win64" fn alias_member(_: Object, handle: &mut u32, alias: u32, index: u32) -> &mut u32 {
    *handle = aliased(alias, index).map_or(0, handle_of);
    handle
}

extern "win64" fn no_location(_: Object, _: u32) -> Object {
    0
}

/// Stands for the list of numbers in a save.
extern "win64" fn place_of_number(_: Object, number: u32) -> u32 {
    if number == 0 {
        return 0;
    }
    let mut saved = lock(&SAVED);
    let place = saved.iter().position(|&other| other == number).unwrap_or_else(|| {
        saved.push(number);
        saved.len() - 1
    });
    place as u32 + 1
}

extern "win64" fn number_at_place(_: Object, place: u32) -> u32 {
    if place == 0 { 0 } else { lock(&SAVED)[place as usize - 1] }
}

extern "win64" fn running_package(_: Object) -> Object {
    lock(&RUNNING)[0]
}

extern "win64" fn running_inputs(_: Object) -> Object {
    lock(&RUNNING)[1]
}

/// The game, in which others answer as above.
fn alone() -> MutexGuard<'static, Game> {
    /// The object that is there while the game saves and loads.
    const SAVE: usize = 0x1_45a7_35c8;
    let mut game = game();
    for (address, stand_in) in [
        (0x1_4015_2950, add_change as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_403f_8980, never as *const c_void),
        (0x1_4047_e610, size_of_reference as *const c_void),
        (0x1_403f_7400, never as *const c_void),
        (0x1_40d7_1a20, never as *const c_void),
        (0x1_405d_cf60, alias as *const c_void),
        (0x1_405d_ce70, alias_member as *const c_void),
        (0x1_405d_d0a0, no_location as *const c_void),
        (0x1_40cd_b160, place_of_number as *const c_void),
        (0x1_40cd_b310, number_at_place as *const c_void),
        (0x1_40e2_a710, running_package as *const c_void),
        (0x1_40e2_a6b0, running_inputs as *const c_void),
    ] {
        // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
        unsafe { game.replace(address, stand_in) };
    }
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        // How the game holds on to references, and its classes for what packages consist of.
        call!(game, 0x1_40d4_d320, fn());
        call!(game, 0x1_406b_2eb0, fn());
        write(SAVE, 0, room(0x40));
    });
    game
}

/// Something in the world of a test.
struct Thing {
    key: ReferenceKey,
    theirs: Object,
    presence: Presence,
}

/// The same world here and in the game: one room, and six things in it, of which the first is the person.
struct Both<'g> {
    game: &'g Game,
    nearness: Nearness,
    /// Also those that only packages name.
    references: References,
    things: Vec<Thing>,
}

const ROOM: FormId = FormId(0x900);
const WORLD: FormId = FormId(0x901);
const QUEST: FormId = FormId(0x902);
const KEYWORD: FormId = FormId(0x903);
const ITEM: FormId = FormId(0x904);
const WEAPON: FormId = FormId(0x905);
/// Where the editor put people.
const ORIGIN: [f32; 3] = [30.0, -40.0, 5.0];
/// The thing that the person is linked to, with any keyword.
const LINKED: usize = 2;

/// Makes a form with this number, which the game finds.
fn make(game: &Game, tag: Tag, id: FormId) -> Object {
    let form = game.create_form(tag).unwrap().address;
    write(form, 0x14, id.0);
    lock(&KNOWN).get_or_insert_default().insert(id.0, form);
    form
}

fn position(random: &mut Random) -> Vec3 {
    let mut number = |most: f32| random.between(-most, most);
    Vec3::new(number(200.0), number(200.0), number(120.0))
}

impl<'g> Both<'g> {
    fn new(game: &'g Game, seed: u32) -> Self {
        lock(&KNOWN).get_or_insert_default().clear();
        lock(&HANDLES).get_or_insert_default().clear();
        let random = &mut Random::new(seed);
        let nearness = game.settings(seed % 4);
        let mut both = Self { game, nearness, references: References::default(), things: Vec::new() };
        let cell = make(game, Cell::TAG, ROOM);
        write(cell, 0x40, 1_u16);
        write(cell, 0x44, 7_u8);
        make(game, World::TAG, WORLD);
        make(game, Keyword::TAG, KEYWORD);
        make(game, Weapon::TAG, WEAPON);
        let bases = [(make(game, Person::TAG, FormId(0x906)), 0x906), (make(game, MiscItem::TAG, ITEM), ITEM.0)];
        for place in 0..6 {
            // People and things.
            let is_actor = place == 0 || place == 3;
            let (base, base_id) = bases[usize::from(!is_actor)];
            let (id, position) = (FormId(0x800 + place), position(random));
            let theirs = both.add_reference(id, is_actor);
            write(theirs, 0xb8, cell);
            write(theirs, 0xd0, [position.x, position.y, position.z, 0.0]);
            write(theirs, 0xe0, base);
            if is_actor {
                write(theirs, 0x2d8, ORIGIN);
                write(theirs, 0x2e4, [0.25, 0.5, 1.25_f32]);
                write(theirs, 0x2f0, cell);
            }
            let presence = Presence {
                position,
                angle: Vec3::ZERO,
                scale: 1.0,
                cell: Some(Link::new(ROOM)),
                space: Some(Space::Room(Link::new(ROOM))),
                is_cell_loaded: true,
                base: Some(Link::new(FormId(base_id))),
                kind: if is_actor { ThingKind::Actor } else { ThingKind::Object },
                shape: None,
                radius: size(id),
                is_absent: false,
                can_move: false,
                floats: false,
            };
            let key = both.references.key(id).unwrap();
            both.things.push(Thing { key, theirs, presence });
        }
        let [person, linked] = [0, LINKED].map(|place| both.things[place].theirs);
        for keyword in [0, find_form(KEYWORD.0)] {
            call!(game, 0x1_4048_1020, fn(Object, Object, Object), person, linked, keyword);
        }
        both
    }

    /// Makes a reference that both sides know.
    fn add_reference(&mut self, id: FormId, is_actor: bool) -> Object {
        const INITIALIZED: u32 = 1 << 3;
        /// With this, the game does not think about whether something has to stay loaded.
        const IS_PERSISTENT: u16 = 1 << 6;
        let theirs = make(self.game, if is_actor { PlacedPerson::TAG } else { PlacedObject::TAG }, id);
        write(theirs, 0x10, INITIALIZED);
        write(theirs, 0x18, read::<u16>(theirs, 0x18) | IS_PERSISTENT);
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, theirs, &mut handle);
        assert_ne!(handle, 0);
        lock(&HANDLES).get_or_insert_default().insert(handle, id);
        self.references.add(if is_actor { Reference::actor(id) } else { Reference::object(id) }).unwrap();
        theirs
    }

    /// How the game holds on to a reference, which it makes if there is none yet.
    fn handle(&mut self, id: FormId) -> u32 {
        if id.0 != 0 && self.references.key(id).is_none() {
            self.add_reference(id, false);
        }
        handle_of(id)
    }

    fn finder(&self, quest: Option<Link<Quest>>) -> Finder<'_, Self> {
        // The inputs find out about each other by themselves.
        let inputs = &|_| unreachable!();
        Finder { person: self.things[0].key, quest, inputs, world: self, nearness: &self.nearness }
    }
}

impl Surroundings for Both<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.references.key(id)
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.references.get(reference).map(Reference::id)
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        self.things.iter().find(|thing| thing.key == reference).map(|thing| thing.presence)
    }

    fn linked(&self, reference: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        (reference == self.things[0].key).then(|| self.things[LINKED].key)
    }

    fn origin(&self, reference: ReferenceKey) -> Option<Spot> {
        let space = Some(Space::Room(Link::new(ROOM)));
        (reference == self.things[0].key).then_some(Spot { position: ORIGIN.into(), heading: 1.25, space })
    }

    fn package_start(&self, reference: ReferenceKey) -> Spot {
        let position = self.presence(reference).unwrap().position;
        Spot { position, heading: 0.0, space: None }
    }

    fn alias(&self, _: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        if alias == GONE { Some(ReferenceKey::default()) } else { self.references.key(aliased(alias, 0)?) }
    }

    fn alias_member(&self, _: Link<Quest>, alias: u32, index: u32) -> Option<ReferenceKey> {
        self.references.key(aliased(alias, index)?)
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        (cell.id == ROOM).then_some(Space::Room(cell))
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        unreachable!()
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        unreachable!()
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        unreachable!()
    }
}

// What inputs are in the game. Each is a part of a larger object, before which is a pointer to another table.

/// Where the functions are in the table of an input.
mod input {
    pub const IS_VALID: usize = 5;
    pub const TYPE: usize = 11;
}

/// Where they are in the other table, for those that are about a place or a target.
mod target {
    pub const AREA: usize = 1;
    pub const IS_AT: usize = 3;
    pub const REFERENCE: usize = 4;
    pub const OBJECT: usize = 5;
    pub const ACCESS: usize = 6;
    pub const IS_TARGET: usize = 7;
    pub const HAS_MORE: usize = 8;
    pub const COUNT: usize = 10;
}

/// Calls a function from the table of an object.
macro_rules! ask {
    ($game:expr, $object:expr, $place:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)*) => {
        call!($game, read(read($object, 0), $place * 8), fn(Object $(, $type)*) $(-> $result)?, $object $(, $argument)*)
    };
}

/// Where the function is that copies an area.
const COPY_AREA: usize = 1;

/// Where an input has its value, and the last of a list of objects.
const VALUE: usize = 0x10;
const OBJECTS: usize = 0x18;
const RADIUS: usize = 0x30;
/// Where the one for an area has it.
const AREA: usize = 8;

impl Both<'_> {
    fn write_place(&mut self, object: Object, place: &PackagePlace) {
        let form = |link: Option<Link<Any>>| link.map_or(0, |link| find_form(link.id.0)) as u64;
        let (kind, value): (i8, u64) = match place.at {
            PlaceChoice::Reference(link) => (0, link.map_or(0, |link| self.handle(link.id)).into()),
            PlaceChoice::Cell(link) => (1, form(link)),
            PlaceChoice::Here => (2, 0),
            PlaceChoice::Start => (3, 0),
            PlaceChoice::Object(link) => (4, form(link)),
            PlaceChoice::Kind(number) => (5, number.into()),
            PlaceChoice::Linked(link) => (6, form(link)),
            PlaceChoice::First => (7, 0),
            PlaceChoice::Alias(number) => (8, number.into()),
            PlaceChoice::PlaceAlias(number) => (9, number.into()),
            PlaceChoice::Interrupt(number) => (10, number.into()),
            PlaceChoice::Input(input) => (11, input.into()),
            PlaceChoice::Myself => (12, 0),
            PlaceChoice::StartCell => (13, 0),
            PlaceChoice::Aliases(number) => (14, number.into()),
            PlaceChoice::Nowhere => (-1, 0),
        };
        write(object, 8, kind);
        write(object, 0xc, place.radius);
        write(object, 0x10, place.place_in_collection);
        write(object, 0x18, value);
    }

    fn write_target(&mut self, object: Object, target: &PackageTarget) {
        let form = |link: Option<Link<Any>>| link.map_or(0, |link| find_form(link.id.0)) as u64;
        let (kind, value): (u8, u64) = match target.who {
            TargetChoice::Reference(link) => (0, link.map_or(0, |link| self.handle(link.id)).into()),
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
        write(object, 0, kind);
        write(object, 8, value);
        write(object, 0x10, target.value);
    }
}

fn link_to(form: Object) -> Option<Link<Any>> {
    id_of(form).link()
}

fn reference_with(handle: u32) -> Option<Link<Any>> {
    lock(&HANDLES).get_or_insert_default().get(&handle).copied().map(Link::new)
}

/// Reads a place of the game, without numbers that mean nothing for its kind.
fn place_at(object: Object) -> PackagePlace {
    let (number, form) = (read::<u32>(object, 0x18), || link_to(read(object, 0x18)));
    let at = match read::<i8>(object, 8) {
        0 => PlaceChoice::Reference(reference_with(number)),
        1 => PlaceChoice::Cell(form()),
        2 => PlaceChoice::Here,
        3 => PlaceChoice::Start,
        4 => PlaceChoice::Object(form()),
        5 => PlaceChoice::Kind(number),
        6 => PlaceChoice::Linked(form()),
        7 => PlaceChoice::First,
        8 => PlaceChoice::Alias(number),
        9 => PlaceChoice::PlaceAlias(number),
        10 => PlaceChoice::Interrupt(number),
        11 => PlaceChoice::Input(number as u8),
        12 => PlaceChoice::Myself,
        13 => PlaceChoice::StartCell,
        14 => PlaceChoice::Aliases(number),
        _ => PlaceChoice::Nowhere,
    };
    plain_place(&PackagePlace { at, radius: read(object, 0xc), place_in_collection: read(object, 0x10) })
}

fn plain_place(place: &PackagePlace) -> PackagePlace {
    let radius = match place.at {
        PlaceChoice::Cell(_) | PlaceChoice::StartCell | PlaceChoice::Nowhere => 0,
        _ => place.radius,
    };
    let place_in_collection = if let PlaceChoice::Aliases(_) = place.at { place.place_in_collection } else { 0 };
    PackagePlace { radius, place_in_collection, ..*place }
}

/// Reads a target of the game.
fn target_at(object: Object) -> PackageTarget {
    let (number, form) = (read::<u32>(object, 8), || link_to(read(object, 8)));
    let who = match read::<u8>(object, 0) {
        0 => TargetChoice::Reference(reference_with(number)),
        1 => TargetChoice::Object(form()),
        2 => TargetChoice::Kind(number),
        3 => TargetChoice::Linked(form()),
        4 => TargetChoice::Alias(number),
        5 => TargetChoice::Interrupt(number),
        6 => TargetChoice::Myself,
        7 => TargetChoice::Keyword(form()),
        8 => TargetChoice::Aliases(number),
        _ => TargetChoice::Nobody,
    };
    PackageTarget { who, value: read(object, 0x10) }
}

/// The inputs in a list of the game, each with its number.
fn inputs_in(list: Object) -> Vec<(u8, Object)> {
    let [values, numbers]: [Object; 2] = read(list, 0);
    (0..read::<u16>(list, 0x10).into()).map(|place| (read(numbers, place), read(values, place * 8))).collect()
}

/// An empty list.
fn empty_list() -> Object {
    room(3)
}

/// Where the game's forms have the list of inputs.
fn list_of(form: Object) -> Object {
    read::<Object>(form, 0x30) + 8
}

impl Both<'_> {
    /// What the game writes into a save. Before, the list of numbers is empty.
    fn written(&self, action: impl FnOnce(Object)) -> Vec<u8> {
        const SIZE: usize = 0x1_0000;
        lock(&SAVED).clear();
        let (mut data, buffer) = (vec![0_u8; SIZE], [0_u64; 8]);
        let buffer = (&raw const buffer).expose_provenance();
        write(buffer, 8, data.as_mut_ptr().expose_provenance());
        write(buffer, 0x10, SIZE as u32);
        action(buffer);
        data.truncate(read::<u32>(buffer, 0x14) as usize);
        data
    }

    /// Lets the game read from a save, and checks that it reads all of that.
    fn loaded(&self, data: &[u8], action: impl FnOnce(Object)) {
        const POSITION: usize = 0x24;
        let buffer = [0_u64; 8];
        let buffer = (&raw const buffer).expose_provenance();
        write(buffer, 8, data.as_ptr().expose_provenance());
        write(buffer, 0x20, data.len() as u32);
        action(buffer);
        assert_eq!(read::<u32>(buffer, POSITION) as usize, data.len(), "the game reads another length");
    }

    /// Writes with a function of ours, and checks that the game has the same bytes and the same list of numbers.
    fn same_bytes(&self, ours: impl FnOnce(&mut Writer<'_>), theirs: impl FnOnce(Object)) -> (Vec<u8>, FormNumbers) {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        ours(&mut writer);
        let (ours, theirs) = (writer.finish(), self.written(theirs));
        assert_eq!(ours, theirs);
        let their_numbers: Vec<_> = lock(&SAVED).iter().copied().map(FormId).collect();
        assert_eq!(numbers.numbers(), their_numbers);
        (ours, numbers)
    }

    /// Checks that an input has the same type and value.
    fn same_value(&self, ours: &Value, theirs: Object) {
        let kind = ask!(self.game, theirs, input::TYPE, fn() -> Object);
        // SAFETY: this is how the game tells the name of a type.
        let kind = unsafe { self.game.text(kind) };
        let pointer = || read::<Object>(theirs, VALUE);
        let name = match ours {
            Value::Bool(value) => {
                assert_eq!(*value, read::<u8>(theirs, 8) & 2 != 0);
                "Bool"
            }
            Value::Int(value) => {
                assert_eq!(*value, read::<i32>(theirs, VALUE));
                "Int"
            }
            Value::Float(value) => {
                assert_eq!(value.to_bits(), read::<u32>(theirs, VALUE));
                "Float"
            }
            Value::Place(place) => {
                assert_eq!(plain_place(place), place_at(pointer()));
                "Location"
            }
            Value::Area(_) => {
                self.same_area(Some(ours), read(theirs, AREA));
                "LocWrapper"
            }
            Value::Reference(target) => {
                assert_eq!(*target, target_at(pointer()));
                "SingleRef"
            }
            Value::Target(target) => {
                assert_eq!(*target, target_at(pointer()));
                "TargetSelector"
            }
            Value::Topic(topic) => {
                let [kind, number]: [u32; 2] = read(theirs, VALUE);
                match topic {
                    TopicChoice::Topic(topic) => {
                        assert_eq!([0, topic.map_or(0, |topic| topic.id.0)], [kind, number]);
                    }
                    TopicChoice::Occasion(letters) => assert_eq!([1, self.occasion(*letters)], [kind, number]),
                }
                "Topic"
            }
            Value::Objects(objects) => {
                assert_eq!(our_objects(self, objects), objects_in(self, theirs));
                "ObjectList"
            }
        };
        assert_eq!(name, kind);
    }

    /// The number of an occasion in the game, which is 0 if it does not know one.
    fn occasion(&self, letters: [u8; 4]) -> u32 {
        const UNKNOWN: u32 = 0x7d;
        let number = call!(self.game, FIND_OCCASION, fn(u32) -> u32, u32::from_le_bytes(letters));
        if number == UNKNOWN { 0 } else { number }
    }

    /// Compares areas by their bytes in a save. That these mean the same is tested with the places.
    fn same_area(&self, ours: Option<&Value>, theirs: Object) {
        let ours = ours.map(|ours| if let Value::Area(area) = ours { area } else { unreachable!() });
        self.same_bytes(
            |writer| Area::save(ours, self, writer),
            |buffer| call!(self.game, 0x1_4002_ab20, fn(Object, Object), buffer, theirs),
        );
    }

    /// Checks that somebody has the same inputs, in the same order.
    fn same_inputs(&self, ours: &Inputs, theirs: Object) {
        let inputs = inputs_in(theirs);
        assert_eq!(
            ours.iter().map(|(number, _)| number).collect::<Vec<_>>(),
            inputs.iter().map(|it| it.0).collect::<Vec<_>>()
        );
        for ((_, ours), (_, theirs)) in ours.iter().zip(inputs) {
            self.same_value(ours, theirs);
        }
    }

    /// Checks that a save says the same about inputs, of which a package has others or none, and that both read it again
    /// in place of those of the package.
    fn same_in_saves(&self, side: &Side, package: Option<&Side>) {
        const SAVE: usize = 0x1_406a_7830;
        const SAVE_ALL: usize = 0x1_406a_7990;
        const LOAD: usize = 0x1_406a_7a80;
        let (bytes, numbers) = self.same_bytes(
            |writer| side.ours.save(package.map(|package| &package.ours), self, writer),
            |buffer| match package {
                Some(package) => {
                    call!(self.game, SAVE, fn(Object, Object, Object), side.theirs, buffer, package.theirs);
                }
                None => call!(self.game, SAVE_ALL, fn(Object, Object), side.theirs, buffer),
            },
        );
        let mut again =
            package.map_or_else(|| Side::new(Inputs::default(), empty_list()), |package| package.copy(self.game));
        let mut reader = Reader::new(&bytes, &numbers, 68);
        again.ours.load(self, &mut reader).unwrap();
        reader.finish().unwrap();
        self.loaded(&bytes, |buffer| call!(self.game, LOAD, fn(Object, Object), again.theirs, buffer));
        self.same_inputs(&again.ours, again.theirs);
    }
}

/// The inputs of somebody here and in the game.
struct Side {
    ours: Inputs,
    theirs: Object,
}

impl Side {
    fn new(ours: Inputs, theirs: Object) -> Self {
        Self { ours, theirs }
    }

    /// The same once more, as the game copies it.
    fn copy(&self, game: &Game) -> Self {
        let theirs = empty_list();
        call!(game, 0x1_406a_6f80, fn(Object, Object), theirs, self.theirs);
        Self { ours: self.ours.clone(), theirs }
    }

    fn add(&mut self, game: &Game, number: u8, ours: Value, theirs: Object) {
        self.ours.set(number, ours);
        assert_eq!(call!(game, ADD, fn(Object, Object, u8) -> u8, self.theirs, theirs, number), number);
    }
}

const FIND_OCCASION: usize = 0x1_4061_95b0;
const ADD: usize = 0x1_406a_7320;
/// The constructor of `CustomActorPackageData`.
const BEGIN: usize = 0x1_40f5_1ee0;
const PACKAGE: Tag = Package::TAG;

/// An object in a list: its reference, what it is, how many, the access, and the bits of its distance and radius.
type PlainObject = (Option<FormId>, Option<FormId>, i32, u32, u32, u32);

/// The bits of the radius of a list of the game, and its objects.
fn objects_in(_: &Both<'_>, list: Object) -> Vec<PlainObject> {
    const SIZE_OF_OBJECT: usize = 0x30;
    let (objects, count): (Object, u32) = (read(list, OBJECTS), read(list, OBJECTS + 0x10));
    let read_one = |object| {
        let reference = reference_with(read(object, 0x10)).map(|link| link.id);
        let item = link_to(read(object, 0x18)).map(|link| link.id);
        (reference, item, read(object, 0x20), read(object, 0x24), read(object, 0x28), read(object, 0x2c))
    };
    (0..count as usize).map(|place| read_one(objects + place * SIZE_OF_OBJECT)).collect()
}

/// The same of a list here.
fn our_objects(both: &Both<'_>, list: &FoundObjects) -> Vec<PlainObject> {
    let read_one = |object: &Found| {
        let [distance, radius] = [object.distance, object.radius].map(f32::to_bits);
        (both.id(object.reference), object.item.map(|it| it.id), object.count, object.access as u32, distance, radius)
    };
    list.objects().iter().map(read_one).collect()
}

/// Calls something for each package of each plugin of the owner.
fn each_package(mut use_record: impl FnMut(&Record<'_>)) {
    fn visit(items: Items<'_>, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == PACKAGE => use_record(&record),
                Item::Record(_) => {}
                Item::Group(group) if matches!(group.kind, plugin::GroupKind::Type(tag) if tag != PACKAGE) => {}
                Item::Group(group) => visit(group.items, use_record),
            }
        }
    }
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut use_record);
    }
}

/// The fields of a package that are about its inputs. The game would look for what others name.
fn inputs_only(data: &[u8]) -> Vec<u8> {
    let mut is_about_inputs = false;
    let mut kept = Vec::new();
    for read in Fields::new(data) {
        let plugin::Field { tag, data: value } = read.unwrap();
        is_about_inputs |= &tag.0 == b"PKCU";
        if is_about_inputs || &tag.0 == b"PKDT" {
            kept.extend([&tag.0[..], &(value.len() as u16).to_le_bytes(), value].concat());
        }
        if &tag.0 == b"XNAM" {
            break;
        }
    }
    kept
}

/// Reads a record. Its links keep the numbers that they have there.
fn read_package(version: u16, data: &[u8]) -> Package {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let record = Record::new(PACKAGE, 0x800, version, data);
    Form::<Package>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}

impl Both<'_> {
    /// The package on both sides. The game looks up what it names, which it does when all plugins are there.
    fn load(&mut self, version: u16, data: &[u8]) -> (Package, Object) {
        let package = read_package(version, data);
        let form = self.game.load_form(PACKAGE, version, data).address;
        // The quest would be looked up as well.
        write(form, 0x70, 0_usize);
        for (input, (_, theirs)) in package.inputs.iter().zip(inputs_in(list_of(form))) {
            match &input.value {
                InputValue::Place(place) => self.write_place(read(theirs, VALUE), place),
                InputValue::Reference(target) | InputValue::Target(target) => {
                    self.write_target(read(theirs, VALUE), target);
                }
                // The game puts it into the load order at once, and there is none here.
                InputValue::Topic(TopicChoice::Topic(topic)) => {
                    write(theirs, VALUE + 4, topic.map_or(0, |topic| topic.id.0));
                }
                _ => {}
            }
        }
        (package, form)
    }
}

/// Everybody who begins one of the owner's packages gets the same inputs as in the game, and finds them by the same
/// numbers. In saves are only those that are not as in the package: here, in one that is based on the same.
#[test]
#[ignore = "needs private/kit, private/pdb and the game's plugins"]
fn packages_of_the_game_give_the_same_inputs() {
    const FIND: usize = 0x1_406a_7120;
    const USES_START: usize = 0x1_406a_77c0;
    const IS_CURRENT: usize = 0x1_4072_05e0;
    /// Where a package has the one that it is based on.
    const TEMPLATE: usize = 0x30;

    let game = alone();
    let mut both = Both::new(&game, 0);
    let (mut count, mut different) = (0, 0);
    let mut before: Option<(Package, Object)> = None;
    let mut last: HashMap<(u32, Vec<u8>), Side> = HashMap::new();
    each_package(|record| {
        let data = record.data().unwrap();
        let (package, form) = both.load(record.version, &inputs_only(&data));
        let ours = Inputs::from(&package);
        let begun = room(5);
        call!(game, BEGIN, fn(Object, Object) -> Object, begun, form);
        let side = Side::new(ours, begun + 8);
        both.same_inputs(&side.ours, side.theirs);
        for number in 0..=u8::MAX {
            let found = call!(game, FIND, fn(Object, u8) -> Object, side.theirs, number);
            let ours = side.ours.get(number);
            assert_eq!(ours.is_some(), found != 0);
            if let Some(ours) = ours {
                both.same_value(ours, found);
            }
        }
        assert_eq!(side.ours.uses_start(), call!(game, USES_START, fn(Object) -> bool, side.theirs));

        both.same_in_saves(&side, None);
        let own = Side::new(Inputs::from(&package), list_of(form));
        both.same_in_saves(&side, Some(&own));
        let numbers = side.ours.iter().map(|(number, _)| number).collect();
        let template = package.based_on.map_or(0, |template| template.id.0);
        if let Some(other) = last.insert((template, numbers), side) {
            both.same_in_saves(&other, Some(&own));
            different += u32::from(other.ours != own.ours);
        }

        // Versions around its own, and around that of a package that it could be based on.
        let is_same = |ours: &Package, template: Option<&(Package, Object)>| {
            let theirs: Object = read(form, 0x30);
            write(theirs, TEMPLATE, template.map_or(0, |template| template.1));
            let version = u32::from(template.map_or(ours.version, |template| template.0.version));
            for saved in [0, version.saturating_sub(1), version, version + 1, 0x1_0000] {
                let is_it = call!(game, IS_CURRENT, fn(Object, u32) -> bool, theirs, saved);
                assert_eq!(is_current(ours, saved, |_| template.map(|template| &template.0)), is_it);
            }
        };
        is_same(&package, None);
        if package.based_on.is_some() {
            is_same(&package, before.as_ref());
        }
        before = Some((package, form));
        count += 1;
    });
    println!("{count} packages, {different} compared with another one");
    assert!(count > 1000 && different > 500, "{count} {different}");
}

/// The fields of a package with some inputs of any type that plugins can have. Some have no numbers.
fn made_up_record(random: &mut Random) -> Vec<u8> {
    let field = |tag: &[u8; 4], value: &[u8]| [tag, &(value.len() as u16).to_le_bytes()[..], value].concat();
    let count = random.below(9);
    let mut data = field(b"PKDT", &[0, 0, 0, 0, 18, 0, 2, 0, 0, 0, 0, 0]);
    data.extend(field(b"PKCU", &[count, 0, 1].map(u32::to_le_bytes).concat()));
    for _ in 0..count {
        let mut numbers = |kinds: u32, count: usize| -> Vec<u8> {
            // The numbers of things in the world, which also do for everything else.
            // The last kind of places is none.
            let kind = if kinds > 15 && random.below(kinds) == 15 { 0xff } else { random.below(kinds.min(15)) };
            let others = (0..count).map(|_| 0x800 + random.below(6));
            [kind].into_iter().chain(others).flat_map(u32::to_le_bytes).collect()
        };
        let places = [
            ("Location", b"PLDT", numbers(16, 3)),
            ("SingleRef", b"PTDA", numbers(9, 2)),
            ("TargetSelector", b"PTDA", numbers(9, 2)),
            ("Topic", b"PDTO", numbers(1, 1)),
            ("Bool", b"CNAM", vec![random.below(2) as u8]),
            ("Int", b"CNAM", random.number().to_le_bytes().into()),
            ("Float", b"CNAM", random.between(-1e6, 1e6).to_le_bytes().into()),
            ("ObjectList", b"CNAM", random.between(0.0, 500.0).to_le_bytes().into()),
        ];
        let (name, tag, value) = &places[random.below(8) as usize];
        data.extend(field(b"ANAM", format!("{name}\0").as_bytes()));
        if random.below(8) > 0 {
            data.extend(field(tag, value));
        }
    }
    let numbered = if random.below(3) == 0 { random.below(count + 1) } else { count };
    for number in 0..numbered {
        data.extend(field(b"UNAM", &[(number as u8) ^ 2]));
    }
    data.extend(field(b"XNAM", &[random.below(255) as u8]));
    data
}

/// The same for packages that no plugin has.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn made_up_packages_give_the_same_inputs() {
    let game = alone();
    let mut both = Both::new(&game, 0);
    for seed in 1..3000 {
        let random = &mut Random::new(seed);
        let (package, form) = both.load(131, &made_up_record(random));
        let begun = room(5);
        call!(game, BEGIN, fn(Object, Object) -> Object, begun, form);
        let side = Side::new(Inputs::from(&package), begun + 8);
        both.same_inputs(&side.ours, side.theirs);
        both.same_in_saves(&side, None);
        // The game also writes a place that was nowhere in the record, although everybody has the same one for it.
        let is_nowhere = |value| matches!(value, InputValue::Place(PackagePlace { at: PlaceChoice::Nowhere, .. }));
        if !package.inputs.iter().any(|input| is_nowhere(input.value)) {
            let own = Side::new(Inputs::from(&package), list_of(form));
            both.same_in_saves(&side, Some(&own));
        }
    }
}

/// A package has all inputs of the one that it is based on, with the same types. So nothing has to be taken from there.
#[test]
#[ignore = "needs the game's plugins"]
fn packages_bring_all_inputs_themselves() {
    // The numbers of links only mean the same within one plugin, and this one is based on no other.
    let mut packages = HashMap::new();
    let mut templates = Vec::new();
    for path in data::files("esm").into_iter().filter(|path| path.ends_with("Fallout4.esm")) {
        fn visit(items: Items<'_>, packages: &mut HashMap<u32, Package>) {
            for item in items {
                match item.unwrap() {
                    Item::Record(record) if record.tag == PACKAGE => {
                        packages.insert(record.id, read_package(record.version, &record.data().unwrap()));
                    }
                    Item::Group(group) if matches!(group.kind, plugin::GroupKind::Type(tag) if tag != PACKAGE) => {}
                    Item::Group(group) => visit(group.items, packages),
                    Item::Record(_) => {}
                }
            }
        }
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut packages);
    }
    for (id, package) in &packages {
        let Some(template) = package.based_on else { continue };
        let types = |package: &Package| -> Vec<_> {
            let kind = |value: &InputValue| std::mem::discriminant(value);
            let mut types: Vec<_> = package.inputs.iter().map(|input| (input.number, kind(&input.value))).collect();
            types.sort_by_key(|&(number, _)| number);
            types
        };
        assert_eq!(types(package), types(&packages[&template.id.0]), "{id:08X}");
        templates.push(template.id);
    }
    assert!(templates.len() > 1000, "{}", templates.len());
}

const TYPES: u32 = 9;

impl Both<'_> {
    fn any_link(&self, random: &mut Random) -> Option<Link<Any>> {
        (random.below(8) > 0).then(|| Link::new(FormId(0x800 + random.below(6))))
    }

    fn any_place(&self, random: &mut Random) -> PackagePlace {
        let number = random.below(8);
        // Nobody has one that is nowhere, as it becomes another one when it is copied.
        let at = match random.below(15) {
            0 => PlaceChoice::Reference(self.any_link(random)),
            1 => PlaceChoice::Cell(Some(Link::new(ROOM))),
            2 => PlaceChoice::Here,
            3 => PlaceChoice::Start,
            4 => PlaceChoice::Object(Some(Link::new(ITEM))),
            5 => PlaceChoice::Kind(number),
            6 => PlaceChoice::Linked((number > 3).then(|| Link::new(KEYWORD))),
            7 => PlaceChoice::First,
            8 => PlaceChoice::Alias(number),
            9 => PlaceChoice::PlaceAlias(number),
            10 => PlaceChoice::Interrupt(number),
            11 => PlaceChoice::Input(number as u8),
            12 => PlaceChoice::Myself,
            13 => PlaceChoice::StartCell,
            _ => PlaceChoice::Aliases(number),
        };
        let radius = [0, 24, 25, 99, 100, random.below(500)][random.below(6) as usize];
        plain_place(&PackagePlace { at, radius, place_in_collection: random.below(3) })
    }

    fn any_target(&self, random: &mut Random) -> PackageTarget {
        let number = random.below(8);
        let who = match random.below(10) {
            0 => TargetChoice::Reference(self.any_link(random)),
            1 => TargetChoice::Object(Some(Link::new(ITEM))),
            2 => TargetChoice::Kind(number),
            3 => TargetChoice::Linked((number > 3).then(|| Link::new(KEYWORD))),
            4 => TargetChoice::Alias(number),
            5 => TargetChoice::Interrupt(number),
            6 => TargetChoice::Myself,
            7 => TargetChoice::Keyword(Some(Link::new(KEYWORD))),
            8 => TargetChoice::Aliases(number),
            _ => TargetChoice::Nobody,
        };
        PackageTarget { who, value: random.integer_between(-1, 3) }
    }

    fn any_found(&self, random: &mut Random) -> Found {
        const ACCESS: [Access; 7] = [
            Access::Own,
            Access::Free,
            Access::FreeInside,
            Access::Theft,
            Access::TheftInside,
            Access::TheftWorn,
            Access::Unknown,
        ];
        Found {
            reference: self.things[random.below(6) as usize].key,
            item: (random.below(2) == 0).then(|| Link::new(ITEM)),
            count: random.integer_between(1, 5),
            access: ACCESS[random.below(7) as usize],
            distance: random.between(0.0, 900.0),
            radius: 0.0,
        }
    }

    /// Lets the game make an input of a type that has this value.
    fn make_input(&mut self, value: &Value, area: Object) -> Object {
        let create = match value {
            Value::Bool(_) => 0x1_406a_d540,
            Value::Float(_) => 0x1_406a_d5c0,
            Value::Int(_) => 0x1_406a_d640,
            Value::Place(_) => 0x1_406a_d6c0,
            Value::Area(_) => 0x1_406a_d730,
            Value::Target(_) => 0x1_406a_d840,
            Value::Topic(_) => 0x1_406b_2cd0,
            Value::Reference(_) => 0x1_406b_2220,
            Value::Objects(_) => 0x1_406b_0b90,
        };
        let theirs = call!(self.game, create, fn() -> Object);
        match value {
            Value::Bool(value) => write(theirs, 8, read::<u64>(theirs, 8) & !2 | u64::from(*value) << 1),
            Value::Int(value) => write(theirs, VALUE, *value),
            Value::Float(value) => write(theirs, VALUE, *value),
            Value::Place(place) => {
                let object = room(4);
                call!(self.game, 0x1_4072_64f0, fn(Object) -> Object, object);
                self.write_place(object, place);
                write(theirs, VALUE, object);
            }
            Value::Area(_) => write(theirs, AREA, area),
            Value::Reference(target) | Value::Target(target) => {
                self.write_target(read(theirs, VALUE), target);
            }
            Value::Topic(TopicChoice::Topic(topic)) => {
                write(theirs, VALUE, [0, topic.map_or(0, |topic| topic.id.0)]);
            }
            Value::Topic(TopicChoice::Occasion(letters)) => write(theirs, VALUE, [1, self.occasion(*letters)]),
            // They are added one by one.
            Value::Objects(_) => {}
        }
        theirs
    }

    /// An input of one of nine types on both sides.
    fn any_input(&mut self, kind: u32, random: &mut Random) -> (Value, Object) {
        let mut area = 0;
        let value = match kind {
            0 => Value::Bool(random.below(2) == 0),
            1 => Value::Int(random.number() as i32),
            2 => Value::Float([0.0, -0.0, 1.5, random.between(-1e6, 1e6)][random.below(4) as usize]),
            3 => Value::Place(self.any_place(random)),
            4 => {
                // Around the person, or a position with a direction and without one.
                let at = [PlaceChoice::Myself, PlaceChoice::Start, PlaceChoice::Here][random.below(3) as usize];
                let place = PackagePlace { at, radius: random.below(300), place_in_collection: 0 };
                let own = self.finder(None).area(&place).unwrap();
                let object = room(4);
                call!(self.game, 0x1_4072_64f0, fn(Object) -> Object, object);
                self.write_place(object, &place);
                let context = [self.things[0].theirs, 0, 0];
                let context = (&raw const context).expose_provenance();
                area = call!(self.game, 0x1_4072_7110, fn(Object, Object) -> Object, object, context);
                // People only have copies.
                area = ask!(self.game, area, COPY_AREA, fn() -> Object);
                Value::Area(kept(&own, &self.finder(None)))
            }
            5 => Value::Reference(self.any_target(random)),
            6 => Value::Target(self.any_target(random)),
            7 if random.below(2) == 0 => Value::Topic(TopicChoice::Topic(
                (random.below(4) > 0).then(|| Link::new(FormId(0xa00 + random.below(3)))),
            )),
            7 => Value::Topic(TopicChoice::Occasion([*b"HELO", *b"GBYE", *b"????"][random.below(3) as usize])),
            _ => Value::Objects(FoundObjects::new([0.0, 150.0][random.below(2) as usize])),
        };
        let theirs = self.make_input(&value, area);
        let Value::Objects(mut objects) = value else { return (value, theirs) };
        write(theirs, RADIUS, if objects == FoundObjects::default() { 0.0 } else { 150.0_f32 });
        for _ in 0..random.below(4) {
            let found = self.any_found(random);
            let object = room(6);
            call!(self.game, 0x1_406a_e930, fn(Object) -> Object, object);
            write(object, 0x10, self.handle(self.id(found.reference).unwrap()));
            write(object, 0x18, found.item.map_or(0, |item| find_form(item.id.0)));
            write(object, 0x20, found.count);
            write(object, 0x24, found.access as u32);
            write(object, 0x28, found.distance);
            call!(self.game, 0x1_406a_f4c0, fn(Object, Object), theirs - 8, object);
            objects.add(found, &self.nearness);
        }
        (Value::Objects(objects), theirs)
    }

    /// Some inputs of any type, with numbers in any order.
    fn any_inputs(&mut self, random: &mut Random) -> Side {
        let mut side = Side::new(Inputs::default(), empty_list());
        for number in 0..8 {
            if random.below(8) > 0 {
                let (ours, theirs) = self.any_input(random.below(TYPES), random);
                side.add(self.game, number ^ 5, ours, theirs);
            }
        }
        side
    }

    /// Checks that an input is about the same thing, and whether it is about something at all.
    fn same_meaning(&self, side: &Side, number: u8, ours: &Value, theirs: Object, quest: Option<Link<Quest>>) {
        let (game, finder) = (self.game, self.finder(quest));
        let person = self.things[0].theirs;
        let (who, context) =
            ([person, usize::from(quest.is_some())], [person, side.theirs, usize::from(quest.is_some())]);
        let [who, context] = [(&raw const who).expose_provenance(), (&raw const context).expose_provenance()];
        // A topic that is missing is nothing to the game. Here all are there.
        let is_valid = ask!(game, theirs, input::IS_VALID, fn(Object) -> bool, who);
        assert_eq!(side.ours.stands_for_something(number, &finder), is_valid, "{ours:?}");

        let (has_area, is_target) = match ours {
            Value::Place(_) | Value::Area(_) => (true, false),
            Value::Reference(_) | Value::Objects(_) => (true, true),
            _ => (false, false),
        };
        let found = side.ours.target(number, &finder);
        let handle = theirs.wrapping_sub(8);
        if is_target {
            let mut reference = 0;
            ask!(game, handle, target::REFERENCE, fn(&mut u32, Object) -> Object, &mut reference, who);
            let reference = reference_with(reference).map(|link| link.id);
            assert_eq!(found.and_then(|found| self.id(found.reference)), reference, "{ours:?}");
            let object = ask!(game, handle, target::OBJECT, fn(Object) -> Object, who);
            assert_eq!(found.and_then(|found| found.object(self)), link_to(object), "{ours:?}");
            let access = ask!(game, handle, target::ACCESS, fn() -> u32);
            let count = ask!(game, handle, target::COUNT, fn() -> i32);
            let has_more = ask!(game, handle, target::HAS_MORE, fn() -> bool);
            match (ours, found) {
                (Value::Objects(objects), found) => {
                    assert_eq!(!objects.objects().is_empty(), has_more);
                    if let Some(found) = found {
                        assert_eq!((found.access as u32, found.count), (access, count));
                    }
                }
                (_, found) => {
                    assert!(!has_more && (access, count) == (Access::Free as u32, 1));
                    assert!(found.is_none_or(|found| (found.access, found.count) == (Access::Free, 1)));
                }
            }
        } else {
            assert_eq!(found, None);
        }
        if !has_area {
            assert!(side.ours.area(number, &finder).is_none());
            return;
        }
        // The entrance of a cell is not in this world.
        let is_known = |at| !matches!(at, PlaceChoice::Cell(_) | PlaceChoice::StartCell);
        // The game would take a number for an address, and crash without an input.
        let names_target = |number| matches!(side.ours.get(number), Some(Value::Reference(_) | Value::Objects(_)));
        if let Value::Place(place) = ours
            && (!is_known(place.at) || matches!(place.at, PlaceChoice::Input(number) if !names_target(number)))
        {
            return;
        }
        let area = ask!(game, handle, target::AREA, fn(Object) -> Object, context);
        let our_area = side.ours.area(number, &finder);
        assert_eq!(our_area.is_some(), area != 0, "{ours:?}");
        if let Some(our_area) = our_area {
            self.same_area(Some(&Value::Area(our_area)), area);
        }
        for thing in &self.things {
            let is_at = ask!(game, handle, target::IS_AT, fn(Object, Object) -> bool, context, thing.theirs);
            assert_eq!(side.ours.is_at(number, thing.key, &finder), is_at, "{ours:?} {:?}", thing.presence);
            if is_target {
                let is_it = ask!(game, handle, target::IS_TARGET, fn(Object, Object) -> bool, who, thing.theirs);
                assert_eq!(side.ours.is_target(number, thing.key, &finder), is_it, "{ours:?}");
            }
        }
    }
}

/// Settings of a test that tries 1,000 worlds, or as many as `PROPTEST_CASES` says. The game never frees their forms.
fn many_worlds() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 1_000, ..config } }
}

const SUBJECTS: [Subject; 8] = [
    Subject::Threat,
    Subject::Dead,
    Subject::Guarded,
    Subject::Trespasser,
    Subject::Opponent,
    Subject::Destination,
    Subject::Commanded,
    Subject::Workstation,
];

proptest! {
    #![proptest_config(many_worlds())]

    #[test]
    #[ignore = "needs private/kit and private/pdb"]
    fn made_up_inputs_mean_the_same(seed: u32) {
        const NAME_SUBJECT: usize = 0x1_406a_7740;
        let game = alone();
        let mut both = Both::new(&game, seed);
        let random = &mut Random::new(seed);
        let mut side = both.any_inputs(random);
        let quest = (random.below(4) > 0).then(|| Link::new(QUEST));
        both.same_inputs(&side.ours, side.theirs);
        for (number, theirs) in inputs_in(side.theirs) {
            both.same_meaning(&side, number, side.ours.get(number).unwrap(), theirs, quest);
        }
        let subject = SUBJECTS[random.below(8) as usize];
        let reference = (random.below(4) > 0).then(|| FormId(0x800 + random.below(6)));
        side.ours.name_subject(subject, reference);
        let handle = both.handle(reference.unwrap_or_default());
        call!(game, NAME_SUBJECT, fn(Object, u32, u32, &u32), side.theirs, subject.number(), subject.number(), &handle);
        both.same_inputs(&side.ours, side.theirs);
    }

    #[test]
    #[ignore = "needs private/kit and private/pdb"]
    fn made_up_inputs_are_the_same_in_saves(seed: u32) {
        let game = alone();
        let mut both = Both::new(&game, seed);
        let random = &mut Random::new(seed);
        let package = both.any_inputs(random);
        both.same_in_saves(&package, None);
        // Some are changed, to the same type or another one.
        let mut side = package.copy(&game);
        for (number, _) in inputs_in(side.theirs) {
            if random.below(2) == 0 {
                let (ours, theirs) = both.any_input(random.below(TYPES), random);
                side.ours.set(number, ours);
                let is_there = call!(game, 0x1_406a_7290, fn(Object, u8, Object) -> bool, side.theirs, number, theirs);
                assert!(is_there);
            }
        }
        both.same_in_saves(&side, Some(&package));
    }
}

/// Each pair of the same type: whether it is in the save, if one is in the package and the other is what somebody has.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn only_what_changed_is_saved() {
    let game = alone();
    let mut both = Both::new(&game, 1);
    let random = &mut Random::new(1);
    let (mut same, mut different) = (0, 0);
    for kind in 0..TYPES {
        let values: Vec<Side> = (0..70)
            .map(|_| {
                let (ours, theirs) = both.any_input(kind, random);
                let mut side = Side::new(Inputs::default(), empty_list());
                side.add(&game, 0, ours, theirs);
                side
            })
            .collect();
        for one in &values {
            for other in &values {
                let (bytes, _) = both.same_bytes(
                    |writer| one.ours.save(Some(&other.ours), &both, writer),
                    |buffer| {
                        call!(game, 0x1_406a_7830, fn(Object, Object, Object), one.theirs, buffer, other.theirs);
                    },
                );
                if bytes == [0] { same += 1 } else { different += 1 }
            }
        }
    }
    assert!(same > 2000 && different > 10_000, "{same} {different}");
}

/// Numbers for new inputs, from any number on.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn new_inputs_get_the_same_numbers() {
    let game = alone();
    let mut both = Both::new(&game, 0);
    for first in [0_u8, 1, 200, 253, 254] {
        let (theirs, random) = (empty_list(), &mut Random::new(first.into()));
        write(theirs, 0x12, first);
        let mut package = Package::default();
        package.next_input = first;
        let mut side = Side::new(Inputs::from(&package), theirs);
        for _ in 0..40 {
            // Some are taken already.
            let number = first.wrapping_add(random.below(60) as u8) % 255;
            if side.ours.get(number).is_none() {
                let (ours, theirs) = both.any_input(0, random);
                side.add(&game, number, ours, theirs);
            }
        }
        for _ in 0..260 {
            let (ours, theirs) = both.any_input(0, random);
            let number = call!(game, ADD, fn(Object, Object, u8) -> u8, side.theirs, theirs, u8::MAX);
            assert_eq!(side.ours.add(ours).unwrap_or(u8::MAX), number);
        }
        both.same_inputs(&side.ours, side.theirs);
        assert_eq!(side.ours.iter().count(), 255);
    }
    // A single number is left, which is the last one that is tried.
    for left in [0_u8, 77, 254] {
        let (theirs, random) = (empty_list(), &mut Random::new(left.into()));
        let mut package = Package::default();
        package.next_input = (left + 1) % 255;
        write(theirs, 0x12, package.next_input);
        let mut side = Side::new(Inputs::from(&package), theirs);
        for number in (0..255).filter(|&number| number != left) {
            let (ours, theirs) = both.any_input(0, random);
            side.add(&game, number, ours, theirs);
        }
        let (ours, theirs) = both.any_input(0, random);
        assert_eq!(call!(game, ADD, fn(Object, Object, u8) -> u8, side.theirs, theirs, u8::MAX), left);
        assert_eq!(side.ours.add(ours), Some(left));
    }
}

/// Where a package with steps has them, and a step its procedure or other steps.
const STEP: usize = 0x20;

/// The fields of a package that does procedures one after the other.
fn record_with(names: &[ProcedureName]) -> Vec<u8> {
    let field = |tag: &[u8; 4], value: &[u8]| [tag, &(value.len() as u16).to_le_bytes()[..], value].concat();
    let count = (names.len() as u32).to_le_bytes();
    let mut data = [
        field(b"PKDT", &[0, 0, 0, 0, 18, 0, 2, 0, 0, 0, 0, 0]),
        field(b"PKCU", &[0; 12]),
        field(b"XNAM", &[0]),
        field(b"ANAM", b"Sequence\0"),
        field(b"CITC", &[0; 4]),
        field(b"PRCB", &[count, [0; 4]].concat()),
    ]
    .concat();
    for name in names {
        data.extend(field(b"ANAM", b"Procedure\0"));
        data.extend(field(b"CITC", &[0; 4]));
        data.extend(field(b"PNAM", format!("{name:?}\0").as_bytes()));
    }
    data
}

/// Where the game has the table of functions of a procedure.
fn class_of(game: &Game, name: ProcedureName) -> Object {
    let package = game.load_form(PACKAGE, 131, &record_with(&[name])).address;
    let steps: Object = read(read(package, 0x30), STEP);
    read(read(read(read(steps, 0x10), 0), PROCEDURE), 0)
}

/// Whether the game looks at conditions each time, which depends on the procedures.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn packages_with_a_forced_greeting_recheck() {
    /// The function of `TESCustomPackageData` for when all forms are there, and where it notes the answer.
    const ALL_ARE_THERE: usize = 0x1_4072_03c0;
    const RECHECKS: usize = 0x3a;
    let game = alone();
    let mut count = 0;
    for &name in ProcedureName::ALL {
        for names in [vec![name], vec![ProcedureName::Wait, name, ProcedureName::Travel]] {
            let data = record_with(&names);
            let form = game.load_form(PACKAGE, 131, &data).address;
            let own: Object = read(form, 0x30);
            call!(game, ALL_ARE_THERE, fn(Object, Object), own, form);
            let rechecks = always_rechecks(&read_package(131, &data).procedures.unwrap());
            assert_eq!(rechecks, read::<u8>(own, RECHECKS) != 0, "{names:?}");
            count += u32::from(rechecks);
        }
    }
    assert!(count > 0);
}

/// Where a step has its procedure.
const PROCEDURE: usize = 0x10;

/// Checks that the game made the same step. It leaves the input at the place `unset` to chance.
fn same_step(game: &Game, ours: &Step, theirs: Object, unset: Option<usize>) {
    /// Where procedures and groups have their flags.
    const FLAGS: usize = 0x28;
    assert_eq!(ours.conditions, CountedConditions::default());
    match &ours.what {
        StepKind::Procedure(procedure) => {
            let theirs: Object = read(theirs, PROCEDURE);
            let name = procedure.name.unwrap();
            assert_eq!((class_of(game, name), procedure.flags), (read(theirs, 0), read(theirs, FLAGS)));
            assert_eq!(procedure.inputs.len(), name.inputs());
            // SAFETY: the place is that of the list in `BGSProcedureBase`, whose items have the number in front.
            let numbers = unsafe { GameForm { address: theirs }.array::<[u8; 8]>(8) };
            for (place, ours) in procedure.inputs.iter().enumerate().filter(|&(place, _)| Some(place) != unset) {
                // What is behind the end of the list is not there either.
                let number = numbers.get(place).map_or(u8::MAX, |number| number[0]);
                assert_eq!(ours.unwrap_or(u8::MAX), number, "{procedure:?} {place}");
            }
        }
        StepKind::Steps(steps) => {
            assert_eq!((steps.order, steps.flags), (StepOrder::Sequence, read(theirs, FLAGS)));
            // SAFETY: the place is that of the list in `BGSProcedureTreeBranch`.
            let children = unsafe { GameForm { address: theirs }.array::<Object>(0x10) };
            assert_eq!(steps.steps.len(), children.len());
            for (ours, theirs) in steps.steps.iter().zip(children) {
                same_step(game, ours, theirs, unset);
            }
        }
    }
}

const CREATE: usize = 0x1_4071_7660;

/// The five packages with steps that the game makes itself.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn the_game_makes_the_same_packages() {
    let game = alone();
    let mut both = Both::new(&game, 2);
    let random = &mut Random::new(2);
    /// Where a person has their process, which is asked for nothing but what is answered here.
    const PROCESS: usize = 0x300;
    for round in 0..50 {
        let package = || call!(game, CREATE, fn(i32) -> Object, Kind::Custom.number().into());
        let thing = &both.things[random.below(2) as usize * 3];
        let (theirs, id) = (thing.theirs, id_of(thing.theirs));
        // Each is a place or an area.
        let places = [0, 1].map(|_| both.any_input(3 + random.below(2), random));
        let [(while_in, their_while_in), (until_in, their_until_in)] = &places;
        let same = |ours: &Made, package: Object, unset| {
            both.same_inputs(&ours.inputs, list_of(package));
            same_step(&game, &ours.step, read(read(package, 0x30), STEP), unset);
        };

        let made = package();
        let steps = read(made, 0x30);
        call!(game, 0x1_4072_0640, fn(Object), steps);
        call!(
            game,
            0x1_4072_07b0,
            fn(Object, Object, Object, Object),
            steps,
            theirs,
            their_while_in - 8,
            their_until_in - 8
        );
        same(&keep_an_eye_on(id, while_in.clone(), until_in.clone()), made, None);

        let made = package();
        let steps = read(made, 0x30);
        call!(game, 0x1_4072_09f0, fn(Object), steps);
        call!(game, 0x1_4072_0b50, fn(Object, Object, Object), steps, theirs, their_while_in - 8);
        same(&warn_to_leave(id, while_in.clone()), made, Some(2));

        let made = package();
        let steps = read(made, 0x30);
        call!(game, 0x1_4072_0d40, fn(Object), steps);
        call!(game, 0x1_4072_1020, fn(Object), steps);
        same(&wait_for_dialogue(), made, None);

        let flight = Flight {
            from: id,
            distance: random.between(0.0, 5000.0),
            goal_radius: random.between(0.0, 500.0),
            avoided_radius: random.between(0.0, 500.0),
            is_quiet: random.below(2) == 0,
            faces_danger: random.below(2) == 0,
        };
        let made = package();
        let steps = read(made, 0x30);
        call!(game, 0x1_4072_18e0, fn(Object), steps);
        call!(
            game,
            0x1_4072_1a80,
            fn(Object, Object, f32, f32, f32, bool, bool),
            steps,
            theirs,
            flight.distance,
            flight.goal_radius,
            flight.avoided_radius,
            flight.is_quiet,
            flight.faces_danger
        );
        same(&flee(&flight), made, None);

        let myself = PackagePlace { at: PlaceChoice::Myself, radius: random.below(300), place_in_collection: 0 };
        let goal = (round % 3 > 0).then(|| both.finder(None).area(&myself).unwrap());
        let their_goal = both.make_input(&Value::Place(myself), 0);
        // The leader is the person, and has a package with steps.
        let leader = both.things[0].theirs;
        write(leader, PROCESS, room(1));
        *lock(&RUNNING) = [package(), room(5)];
        let following = Following {
            leader: id_of(leader),
            destination: goal.map(|goal| kept(&goal, &both.finder(None))),
            min_radius: random.between(0.0, 500.0),
            max_radius: random.between(0.0, 500.0),
            rides: random.below(2) == 0,
        };
        let made = package();
        let same = |ours: &Made| {
            // The leader's place is only copied for those who get the package.
            let side = Side::new(ours.inputs.clone(), list_of(made)).copy(&game);
            both.same_inputs(&side.ours, side.theirs);
            same_step(&game, &ours.step, read(read(made, 0x30), STEP), None);
        };
        call!(
            game,
            0x1_4072_1260,
            fn(Object, Object, Object, f32, f32, bool, bool),
            read(made, 0x30),
            leader,
            if goal.is_some() { their_goal - 8 } else { 0 },
            following.min_radius,
            following.max_radius,
            following.rides,
            false
        );
        write(leader, PROCESS, 0_usize);
        same(&follow_escort(&following));
    }
}

const SET_KIND: usize = 0x1_4071_8190;

/// Makes a package to explore one of another kind, as the game does not make all kinds at once.
fn make_older(game: &Game, kind: Kind) -> Object {
    let package = call!(game, CREATE, fn(i32) -> Object, Kind::Explore.number().into());
    call!(game, SET_KIND, fn(Object, i32), package, kind.number().into());
    package
}

/// Where a package of an older kind has what only its kind has.
const DETAILS: usize = 0x30;
const PLACE: usize = 0x38;
const TARGET: usize = 0x40;
const TOPIC: FormId = FormId(0xa00);

/// What may be missing.
fn there<T>(object: Object, read: fn(Object) -> T) -> Option<T> {
    (object != 0).then(|| read(object))
}

/// Reads what a package of a kind has in the game.
fn details_at(kind: Kind, object: Object) -> Option<Details> {
    let place = |offset| there(read(object, offset), place_at);
    let flag = |offset| read::<u8>(object, offset) != 0;
    Some(match kind {
        Kind::Follow => Details::Follow { start: place(8), start_radius: read(object, 0x10) },
        Kind::Escort => Details::Escort { search: place(8), follow_radius: read(object, 0x10) },
        Kind::Eat => Details::Eat { search: place(8) },
        Kind::UseItemAt => Details::UseItem { search: place(8) },
        Kind::Ambush => Details::Ambush { hideout: place(8) },
        Kind::Patrol => Details::Patrol { repeats: flag(8), starts_at_nearest: flag(9) },
        Kind::Dialogue | Kind::InGameDialogue => Details::Talk(Talk {
            topic: link_to(read(object, 0x10)).map(|topic| Link::new(topic.id)),
            field_of_view: read(object, 8),
            no_head_tracking: flag(0x20),
            leaves_target_alone: flag(0x21),
            speaker_moves: flag(0x22),
            only_says: flag(0x28),
            trigger: [Trigger::None, Trigger::Distance, Trigger::Place][read::<u32>(object, 0x2c) as usize],
            start_distance: read(object, 0x24),
            place: place(0x18),
        }),
        Kind::UseWeapon => Details::Shoot(Shoot {
            weapon: link_to(read(object, 0x30)).map(|weapon| Link::new(weapon.id)),
            at: there(read(object, 8), target_at),
            place: place(0x10),
            always_hits: flag(0x18),
            does_no_damage: flag(0x19),
            crouches: flag(0x1a),
            holds_fire: flag(0x1b),
            fires_volleys: flag(0x1c),
            repeats: flag(0x1d),
            bursts: read(object, 0x1e),
            min_shots: read(object, 0x20),
            max_shots: read(object, 0x22),
            min_wait: read(object, 0x24),
            max_wait: read(object, 0x28),
        }),
        _ => return None,
    })
}

fn same_older(ours: &Older, theirs: Object) {
    let kind = ours.kind();
    assert_eq!(kind.number(), read::<i8>(theirs, 0x24));
    assert_eq!(ours.place, there(read(theirs, PLACE), place_at), "{kind:?}");
    assert_eq!(ours.target, there(read(theirs, TARGET), target_at), "{kind:?}");
    assert_eq!(ours.details().cloned(), details_at(kind, read(theirs, DETAILS)), "{kind:?}");
    assert_eq!(ours.kind_flags, read::<u16>(theirs, 0x2a), "{kind:?}");
    let flags = Flags::from_bits_retain(read(theirs, 0x20));
    assert_eq!(ours.flags & Flags::WEAPON_DRAWN, flags & Flags::WEAPON_DRAWN, "{kind:?}");
}

impl Both<'_> {
    /// Gives a package a place, a target and a second place, or takes them away.
    fn set_parts(&mut self, ours: &mut Older, theirs: Object, random: &mut Random) {
        const SET_PLACE: usize = 0x1_4071_86e0;
        const SET_SECOND_PLACE: usize = 0x1_4071_8790;
        const SET_TARGET: usize = 0x1_4071_8a60;
        let place = |both: &mut Self, random: &mut Random| {
            let place = (random.below(4) > 0).then(|| plain_place(&both.any_place(random)));
            let object = place.map_or(0, |place| {
                let object = room(4);
                both.write_place(object, &place);
                object
            });
            (place, object)
        };
        let (own, object) = place(self, random);
        ours.place = own;
        call!(self.game, SET_PLACE, fn(Object, Object), theirs, object);
        let (own, object) = place(self, random);
        ours.set_second_place(own);
        call!(self.game, SET_SECOND_PLACE, fn(Object, Object), theirs, object);
        ours.target = (random.below(4) > 0).then(|| self.any_target(random));
        let object = ours.target.map_or(0, |target| {
            let object = room(3);
            self.write_target(object, &target);
            object
        });
        call!(self.game, SET_TARGET, fn(Object, Object), theirs, object);
    }
}

/// Packages of each older kind, made new and out of each other kind, have the same parts.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn older_packages_have_the_same_parts() {
    const SECOND_PLACE: usize = 0x1_4071_7ee0;
    const SEARCH_PLACE: usize = 0x1_4071_7f60;
    const TOPIC_OF: usize = 0x1_4071_8000;

    let game = alone();
    let mut both = Both::new(&game, 3);
    let random = &mut Random::new(3);
    let create = |kind: Kind| call!(game, CREATE, fn(i32) -> Object, kind.number().into());
    let mut made = 0;
    for &first in Kind::ALL {
        let theirs = create(first);
        assert_eq!(Older::new(first).is_some(), theirs != 0, "{first:?}");
        let Some(ours) = Older::new(first) else { continue };
        same_older(&ours, theirs);
        made += 1;
        for &second in Kind::ALL {
            let (mut ours, theirs) = (Older::new(first).unwrap(), create(first));
            both.set_parts(&mut ours, theirs, random);
            (ours.kind_flags, ours.flags) = (0x1234, Flags::empty());
            write(theirs, 0x2a, 0x1234_u16);
            write(theirs, 0x20, 0_u32);
            if let Some(Details::Talk(talk)) = ours.details_mut() {
                talk.topic = Some(Link::new(TOPIC));
                write(read(theirs, DETAILS), 0x10, find_form(TOPIC.0));
            }
            same_older(&ours, theirs);
            let place = |address| there(call!(game, address, fn(Object) -> Object, theirs), place_at);
            assert_eq!(ours.second_place().copied(), place(SECOND_PLACE), "{first:?}");
            assert_eq!(ours.search_place().copied(), place(SEARCH_PLACE), "{first:?}");
            let topic = link_to(call!(game, TOPIC_OF, fn(Object) -> Object, theirs));
            assert_eq!(ours.topic().map(|topic| topic.id), topic.map(|topic| topic.id));
            ours.set_kind(second);
            call!(game, SET_KIND, fn(Object, i32), theirs, second.number().into());
            same_older(&ours, theirs);
        }
    }
    println!("{made} kinds can be made");
}

fn any_details(both: &Both<'_>, kind: Kind, random: &mut Random) -> Option<Details> {
    let place = (random.below(3) > 0).then(|| plain_place(&both.any_place(random)));
    let number = random.between(-10.0, 500.0);
    let mut flag = || random.below(2) == 0;
    Some(match kind {
        Kind::Follow => Details::Follow { start: place, start_radius: number },
        Kind::Escort => Details::Escort { search: place, follow_radius: random.number() },
        Kind::Eat => Details::Eat { search: place },
        Kind::UseItemAt => Details::UseItem { search: place },
        Kind::Ambush => Details::Ambush { hideout: place },
        Kind::Patrol => Details::Patrol { repeats: flag(), starts_at_nearest: flag() },
        Kind::Dialogue => Details::Talk(Talk {
            topic: flag().then(|| Link::new(TOPIC)),
            field_of_view: number,
            no_head_tracking: flag(),
            leaves_target_alone: flag(),
            speaker_moves: flag(),
            only_says: flag(),
            trigger: [Trigger::None, Trigger::Distance, Trigger::Place][random.below(3) as usize],
            start_distance: random.between(0.0, 500.0),
            place,
        }),
        Kind::UseWeapon => Details::Shoot(Shoot {
            weapon: flag().then(|| Link::new(WEAPON)),
            at: None,
            place,
            always_hits: flag(),
            does_no_damage: flag(),
            crouches: flag(),
            holds_fire: flag(),
            fires_volleys: flag(),
            repeats: flag(),
            bursts: random.number() as u16,
            min_shots: random.number() as u16,
            max_shots: random.number() as u16,
            min_wait: number,
            max_wait: random.between(0.0, 9.0),
        }),
        _ => return None,
    })
}

/// What only some older kinds have is the same bytes, and the game reads ours as we do.
#[test]
#[ignore = "needs private/kit and private/pdb"]
fn older_packages_are_the_same_in_saves() {
    /// The functions of each kind that read and write.
    const KINDS: [(Kind, usize, usize); 8] = [
        (Kind::Ambush, 0x1_4071_fc50, 0x1_4071_fbd0),
        (Kind::Dialogue, 0x1_4072_2c00, 0x1_4072_2a70),
        (Kind::Eat, 0x1_4072_3020, 0x1_4072_2fa0),
        (Kind::Escort, 0x1_4072_33e0, 0x1_4072_3340),
        (Kind::Follow, 0x1_4072_37a0, 0x1_4072_36f0),
        (Kind::Patrol, 0x1_4072_3a70, 0x1_4072_39f0),
        (Kind::UseItemAt, 0x1_4072_3e50, 0x1_4072_3dd0),
        (Kind::UseWeapon, 0x1_4072_48f0, 0x1_4072_4690),
    ];
    let game = alone();
    let both = Both::new(&game, 4);
    make(&game, Topic::TAG, TOPIC);
    let random = &mut Random::new(4);
    for (kind, load, save) in KINDS {
        for _ in 0..200 {
            let mut details = any_details(&both, kind, random).unwrap();
            if let Details::Shoot(shoot) = &mut details {
                shoot.at = (random.below(3) > 0).then(|| both.any_target(random));
            }
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            details.save(&mut writer);
            let bytes = writer.finish();
            lock(&SAVED).clear();

            // What a new one has and the save does not, stays.
            let mut again = Older::new(Kind::Explore).unwrap();
            again.set_kind(kind);
            let theirs: Object = read(make_older(&game, kind), DETAILS);
            let mut reader = Reader::new(&bytes, &numbers, 68);
            again.details_mut().unwrap().load(&mut reader).unwrap();
            reader.finish().unwrap();
            both.loaded(&bytes, |buffer| call!(game, load, fn(Object, Object), theirs, buffer));
            assert_eq!(again.details().cloned(), details_at(kind, theirs));
            both.same_bytes(
                |writer| again.details().unwrap().save(writer),
                |buffer| call!(game, save, fn(Object, Object), theirs, buffer),
            );
        }
    }
}
