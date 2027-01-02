//! What references carry with them: the game's own functions answer the same about the same references.
//!
//! The game makes the references, the forms and the lists itself, and its own functions fill them. So these tests know
//! no more of its objects than where a reference has its base, its flags and its list.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::c_void,
    fs,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::plugin::{
    self, Field as PlacedField, Fields, GroupKind, Header, Item as PluginItem, Items, Record, Tag,
};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    activator::{Activator, Furniture, Terminal},
    cell::Cell,
    furnishing::{Container, Door as DoorBase, IdleMarker},
    item::MiscItem,
    keyword::Keyword,
    load_order::{Found, LoadOrder, Plugin, Slot},
    person::Person,
    placed::{
        self, EnableParent, Placed, PlacedGrenade, PlacedHazard, PlacedMissile, PlacedObject, PlacedPerson, Teleport,
    },
    record::Origin,
    zone::EncounterZone,
};
use f4_oracle::{
    assert_same, data,
    game::{Game, game, text as text_of},
    numbers::{many_cases, number, same},
    records::GameForm,
};
use f4_save::ReferenceChanges;
use f4_world::{
    Reference, ReferenceKey, References, Scale,
    door::Door,
    enabling::EnableParent as EnableLink,
    extra::MapMarker,
    item::{GivenName, Item, NameSource},
    links::LinkedChild,
    lock::{Difficulty, Lock, LockLevels},
    ownership::{Around, Owner, Ownership, Who},
};
use glam::Vec3;
use proptest::prelude::*;

/// A list of extra data, or another object of the game.
type Object = usize;

/// The flag in memory of a form that is ready for use.
const IS_INITIALIZED: u32 = 1 << 3;

/// What the game's functions told the rest of the game while a test ran: the number of a reference, with what changed,
/// or with nothing if its lock did.
static TOLD: Mutex<Vec<(FormId, Option<u32>)>> = Mutex::new(Vec::new());
/// The forms that the game finds by number.
static KNOWN: Mutex<Vec<(FormId, Object)>> = Mutex::new(Vec::new());

fn told() -> MutexGuard<'static, Vec<(FormId, Option<u32>)>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn known() -> MutexGuard<'static, Vec<(FormId, Object)>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id_of(form: Object) -> FormId {
    // SAFETY: all forms have their number there.
    FormId(unsafe { GameForm { address: form }.get(0x14) })
}

/// Stands in for what notes that a reference has to be saved.
extern "win64" fn add_change(reference: Object, changes: u32) -> bool {
    told().push((id_of(reference), Some(changes)));
    true
}

/// Stands in for what tells scripts that a lock changed.
extern "win64" fn lock_changed(reference: &Object) {
    told().push((id_of(*reference), None));
}

/// Stands in for what finds a form by its number.
extern "win64" fn find_form(id: u32) -> Object {
    known().iter().find(|(known, _)| known.0 == id).map_or(0, |&(_, form)| form)
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// The game, which has no saves, scripts and forms but those of this test.
fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    known().clear();
    told().clear();
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2950, add_change as *const c_void);
        game.replace(0x1_4043_6740, lock_changed as *const c_void);
        game.replace(0x1_4015_2c90, find_form as *const c_void);
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static HAS_PLACES: OnceLock<()> = OnceLock::new();
    HAS_PLACES.get_or_init(|| call!(game, 0x1_40d4_d320, fn()));
    game
}

/// Runs `action` while the game calls a stand-in, which must have the signature of the function at this address.
fn with_stand_in(game: &mut Game, address: usize, stand_in: *const c_void, action: impl FnOnce(&Game)) {
    // SAFETY: the stand-ins below have the signatures of the originals.
    unsafe { game.with_replaced(address, stand_in, action) }
}

/// Writes into an object of the game.
fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// Makes a form with this number, which the game finds.
fn make(game: &Game, tag: Tag, id: FormId) -> Object {
    let form = game.create_form(tag).unwrap().address;
    write(form, 0x14, id.0);
    known().push((id, form));
    form
}

/// Kinds of bases, whose numbers are their places here.
const BASES: [Tag; 7] =
    [MiscItem::TAG, DoorBase::TAG, Activator::TAG, Container::TAG, Furniture::TAG, IdleMarker::TAG, Terminal::TAG];

/// The field of a door that opens by itself.
const OPENS_BY_ITSELF: [u8; 7] = *b"FNAM\x01\x00\x02";

/// One form for each of [`BASES`], and a door that opens by itself, from a plugin that is made here. Their numbers begin with 0x800.
fn bases() -> Forms {
    let header = |tag: &[u8; 4], size: usize, numbers: [u32; 4]| {
        let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
        tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect::<Vec<u8>>()
    };
    let mut plugin = header(b"TES4", 0, [1, 0, 0, 131]);
    for (place, tag) in BASES.into_iter().enumerate() {
        plugin.extend(header(b"GRUP", 48, [u32::from_le_bytes(tag.0), 0, 0, 0]));
        plugin.extend(header(&tag.0, 0, [0, base_id(place).0, 0, 131]));
    }
    let size = OPENS_BY_ITSELF.len();
    plugin.extend(header(b"GRUP", 48 + size, [u32::from_le_bytes(*b"DOOR"), 0, 0, 0]));
    plugin.extend(header(b"DOOR", size, [0, base_id(BASES.len()).0, 0, 131]));
    plugin.extend(OPENS_BY_ITSELF);
    let mut forms = Forms::default();
    let made_up = Plugin {
        name: "made up.esm".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0),
        masters: Vec::new(),
    };
    forms.load(&made_up, &plugin, None).unwrap();
    assert!(BASES.iter().enumerate().all(|(place, &tag)| forms.type_of(base_id(place)) == Some(tag)));
    forms
}

fn base_id(place: usize) -> FormId {
    FormId(0x800 + place as u32)
}

/// The same references here and in the game.
struct Both<'g> {
    game: &'g Game,
    ours: References,
    keys: Vec<ReferenceKey>,
    theirs: Vec<Object>,
    bases: Vec<Object>,
}

impl<'g> Both<'g> {
    fn new(game: &'g Game) -> Self {
        let bases = BASES.into_iter().enumerate().map(|(place, tag)| make(game, tag, base_id(place)));
        Self { game, ours: References::default(), keys: Vec::new(), theirs: Vec::new(), bases: bases.collect() }
    }

    fn id(place: usize) -> FormId {
        FormId(0x0100_0000 + place as u32)
    }

    fn link(place: usize) -> Link<Any> {
        Link::new(Self::id(place))
    }

    /// Adds a thing of one of the [`BASES`], and gives its place.
    fn add(&mut self, base: usize) -> usize {
        /// The game never moves it between those that are there for now and for good.
        const IS_PERSISTENT: u16 = 1 << 6;
        let place = self.theirs.len();
        let theirs = make(self.game, PlacedObject::TAG, Self::id(place));
        write(theirs, 0x10, IS_INITIALIZED);
        write(theirs, 0x18, read::<u16>(theirs, 0x18) | IS_PERSISTENT);
        write(theirs, 0xe0, self.bases[base]);
        self.theirs.push(theirs);
        let mut ours = Reference::object(Self::id(place));
        ours.base = Some(Link::new(base_id(base)));
        self.keys.push(self.ours.add(ours).unwrap());
        place
    }

    fn list(&self, place: usize) -> Object {
        read(self.theirs[place], 0x100)
    }

    fn handle(&self, place: usize) -> u32 {
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, self.theirs[place], &mut handle);
        assert_ne!(handle, 0);
        handle
    }

    /// Lets one lead to another.
    fn lead(&mut self, from: usize, to: usize, position: Vec3, angle: Vec3, flags: u8) {
        const SIZE: usize = 0x28;
        let teleport = Box::leak(Box::new([0_u64; SIZE / 8])).as_mut_ptr().expose_provenance();
        call!(self.game, 0x1_400d_fe90, fn(Object) -> Object, teleport);
        write(teleport, 8, self.handle(to));
        write(teleport, 0xc, [position.to_array(), angle.to_array()]);
        write(teleport, 0x24, flags);
        call!(self.game, 0x1_4008_63c0, fn(Object, Object) -> Object, self.list(from), teleport);
        let door = Door { other: Some(Self::link(to)), position, angle, flags, cell: None };
        self.ours.set_door(self.keys[from], Some(door));
    }

    /// Gives one a lock.
    fn add_lock(&mut self, place: usize, level: u8, flags: u8) {
        let lock = call!(self.game, 0x1_4047_fd20, fn(Object) -> Object, self.theirs[place]);
        write(lock, 0, level);
        write(lock, 0x10, flags);
        self.ours.extra.locks.insert(self.keys[place], Lock { level, flags, ..Lock::default() });
    }

    /// Forgets what both noted until now.
    fn forget_changes(&mut self) {
        told().clear();
        for &key in &self.keys {
            self.ours.get_mut(key).unwrap().changes = ReferenceChanges::empty();
        }
    }

    /// Checks that the same references have to be saved, for the same reasons.
    fn same_changes(&self) {
        for (place, &key) in self.keys.iter().enumerate() {
            let told = told();
            let changes = told.iter().filter(|(id, _)| *id == Self::id(place)).filter_map(|&(_, changes)| changes);
            let changes = changes.fold(0, |all, changes| all | changes);
            assert_eq!(self.ours.get(key).unwrap().changes.bits(), changes, "{place}");
        }
    }
}

/// Picks one place of so many, or none.
fn maybe(random: &mut Random, count: usize) -> Option<usize> {
    (random.below(3) > 0).then(|| random.below(count as u32) as usize)
}

/// Numbers that a broken mod can have.
fn number_of_mod() -> impl Strategy<Value = f32> {
    prop_oneof![20 => number(), 1 => Just(f32::NAN), 1 => Just(f32::INFINITY), 1 => Just(f32::NEG_INFINITY)]
}

/// Settings of a test whose cases make forms, which the game never frees.
fn few_cases() -> ProptestConfig {
    ProptestConfig { cases: 300, ..ProptestConfig::default() }
}

/// The number of a form that the game found. Links in records that nobody looked for are still numbers.
fn number_of(form: Object) -> Option<FormId> {
    match u32::try_from(form) {
        Ok(0) => None,
        Ok(number) => Some(FormId(number)),
        Err(_) => Some(id_of(form)),
    }
}

/// The level of places for the test of locks, which the game would ask the whole world for.
static LEVEL: AtomicU16 = AtomicU16::new(0);

extern "win64" fn level_of_place(_: Object, _: bool) -> u16 {
    LEVEL.load(Ordering::Relaxed)
}

/// How much health things have when they are new.
static FULL_HEALTH: AtomicU32 = AtomicU32::new(0);

extern "win64" fn full_health(_: Object, _: Object) -> u32 {
    FULL_HEALTH.load(Ordering::Relaxed)
}

/// Whether the player has the perk that forgives a broken lock.
static FORGIVES: AtomicBool = AtomicBool::new(false);

extern "win64" fn entry_point(_: u32, _: Object, value: &mut f32) -> bool {
    *value = f32::from(u8::from(FORGIVES.load(Ordering::Relaxed)));
    true
}

fn number_of_difficulty(difficulty: Difficulty) -> i32 {
    match difficulty {
        Difficulty::Easy => 0,
        Difficulty::Average => 1,
        Difficulty::Hard => 2,
        Difficulty::VeryHard => 3,
        Difficulty::NeedsKey => 4,
        Difficulty::Inaccessible => 5,
        Difficulty::NeedsTerminal => 6,
        Difficulty::Barred => 7,
        Difficulty::Chained => 8,
    }
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn locks_are_as_hard(seed: u32, level: u8, flags: u8, place: u16, tries in 0_u32..4, forgives: bool) {
        let mut game = alone();
        let levels: LockLevels = game.settings(seed);
        let lock = Lock { level, flags, failed_tries: tries, key: None };
        let theirs = [u64::from(level), 0, u64::from(tries) << 32 | u64::from(flags)];
        let theirs = theirs.as_ptr().expose_provenance();
        LEVEL.store(place, Ordering::Relaxed);
        FORGIVES.store(forgives, Ordering::Relaxed);
        const SOMEWHERE: Object = 1;
        let level = lock.level_at(place, &levels);
            with_stand_in(&mut game, 0x1_4047_f570, level_of_place as *const c_void, |game| {
                assert_eq!(level, call!(game, 0x1_400b_7db0, fn(Object, Object) -> i32, theirs, SOMEWHERE));
                let difficulty = number_of_difficulty(levels.difficulty(level));
                assert_eq!(difficulty, call!(game, 0x1_400b_7d40, fn(Object, Object) -> i32, theirs, SOMEWHERE));
            });
            with_stand_in(&mut game, 0x1_4056_0d00, entry_point as *const c_void, |game| {
                assert_eq!(lock.is_broken(forgives), call!(game, 0x1_400b_7e30, fn(Object) -> bool, theirs));
            });
        let difficulty = levels.difficulty(level);
        let is_closed = call!(game, 0x1_400b_7e90, fn(i32) -> bool, number_of_difficulty(difficulty));
        assert_eq!(difficulty.is_closed_for_good(), is_closed);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn sizes_are_the_same(factor in prop_oneof![number(), any::<f32>()]) {
        static THING: OnceLock<Object> = OnceLock::new();
        let game = alone();
        let thing = *THING.get_or_init(|| game.create_form(PlacedObject::TAG).unwrap().address);
        call!(game, 0x1_403f_85b0, fn(Object, f32), thing, factor);
        let scale = Scale::from_factor(factor);
        assert_eq!(scale.hundredths(), read::<u16>(thing, 0x108));
        assert_same!(scale.factor(), call!(game, 0x1_403f_8540, fn(Object) -> f32, thing));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn items_have_the_same_count_and_health(
        counts in prop::collection::vec(any::<i16>(), 1..3),
        healths in prop::collection::vec(prop_oneof![number(), Just(1.0), Just(-1.0), Just(0.0)], 1..3),
        full in prop_oneof![Just(0), 1_u32..2000],
        points in number(),
    ) {
        static THING: OnceLock<Object> = OnceLock::new();
        const NOT_KNOWN: f32 = -1.0;
        let mut game = alone();
        let list: Object = read(*THING.get_or_init(|| game.create_form(PlacedObject::TAG).unwrap().address), 0x100);
        let mut item = Item::default();
        item.set_health(1.0);
        call!(game, 0x1_4008_6ec0, fn(Object, f32), list, 1.0);
        for count in counts {
            item.set_count(count);
            call!(game, 0x1_4008_6fb0, fn(Object, i16), list, count);
            assert_eq!(i32::from(item.count()), call!(game, 0x1_4008_b350, fn(Object) -> i32, list));
        }
        let same_health = |game: &Game, item: &Item| {
            let theirs = call!(game, 0x1_4008_b320, fn(Object) -> f32, list);
            assert!(same(item.health().unwrap_or(NOT_KNOWN), theirs), "{item:?} {theirs}");
            assert_eq!(item.is_broken(), call!(game, 0x1_4008_b240, fn(Object) -> u32, list) != 0);
            assert_eq!(item.is_damaged(), call!(game, 0x1_4008_b270, fn(Object) -> bool, list));
        };
        for health in healths {
            item.set_health(health);
            call!(game, 0x1_4008_6ec0, fn(Object, f32), list, health);
            same_health(&game, &item);
        }
        FULL_HEALTH.store(full, Ordering::Relaxed);
            with_stand_in(&mut game, 0x1_4015_acb0, full_health as *const c_void, |game| {
                let same_points = |item: &Item| {
                    let theirs = call!(game, 0x1_4008_b2b0, fn(Object, Object) -> f32, list, 0);
                    assert!(same(item.health_points(full).unwrap_or(NOT_KNOWN), theirs), "{item:?} {theirs}");
                };
                same_points(&item);
                item.set_health_points(points, full);
                call!(game, 0x1_4008_6e60, fn(Object, Object, f32), list, 0, points);
                same_health(game, &item);
                same_points(&item);
            });
    }
}

/// The name that the game shows for a thing whose base has the name `base`. If there is a `title`, it comes from a
/// message with that, and then somebody gives it the names that are `written`.
fn name_in_game(base: &str, title: Option<&str>, written: &[String]) -> String {
    let game = alone();
    let text = |tag: &[u8; 4], text: &str| {
        let size = (text.len() as u16 + 1).to_le_bytes();
        [&tag[..], &size, text.as_bytes(), &[0]].concat()
    };
    let thing = game.create_form(PlacedObject::TAG).unwrap().address;
    write(thing, 0xe0, game.load_form(MiscItem::TAG, 131, &text(b"FULL", base)).address);
    let list: Object = read(thing, 0x100);
    if let Some(title) = title {
        const NO_INSTANCE: u32 = 0;
        let message = game.load_form(Tag(*b"MESG"), 131, &text(b"FULL", title)).address;
        call!(game, 0x1_4008_9300, fn(Object, Object, Object, u32), list, message, 0, NO_INSTANCE);
    }
    for name in written {
        let name = [name.as_bytes(), &[0]].concat();
        call!(game, 0x1_4008_9440, fn(Object, *const u8), list, name.as_ptr());
    }
    let name = call!(game, 0x1_4040_b760, fn(Object) -> *const u8, thing);
    // SAFETY: the game gives text that ends with a zero, or nothing.
    if name.is_null() { String::new() } else { unsafe { text_of(name) } }
}

/// The same name here.
fn name_here(base: &str, title: Option<&str>, written: &[String]) -> String {
    let mut item = Item::default();
    if title.is_some() {
        item.name = Some(GivenName { source: NameSource::Message(Link::new(FormId(1))), ..GivenName::default() });
    }
    for name in written {
        item.rename(name);
    }
    item.name.as_ref().map_or_else(|| base.to_owned(), |name| name.text(base, |_| title))
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_loses_text_behind_unknown_tags() {
    let title = Some("<A.NameCap=b> of <BaseName>");
    assert_eq!(name_in_game("iron", title, &[]), "<A.Name");
    assert_eq!(name_here("iron", title, &[]), "<A.NameCap=b> of iron");
}

/// Gives a list of the game an owner, a rank and a global.
fn give(game: &Game, list: Object, ownership: &Ownership) {
    if let Some(owner) = ownership.owner {
        let id = match owner.who {
            Who::Base(base) => base.id,
            Who::Actor(actor) => actor,
        };
        call!(game, 0x1_4008_6740, fn(Object, Object, bool), list, find_form(id.0), owner.is_no_crime);
    }
    call!(game, 0x1_4008_6ab0, fn(Object, i32), list, ownership.rank.unwrap_or(-1));
    let global = ownership.global.map_or(0, |global| find_form(global.id.0));
    call!(game, 0x1_4008_69d0, fn(Object, Object), list, global);
}

fn any_ownership(random: &mut Random) -> Ownership {
    let who = match random.below(4) {
        0 => Some(Who::Base(Link::new(PERSON))),
        1 => Some(Who::Actor(ACTOR)),
        _ => None,
    };
    Ownership {
        owner: who.map(|who| Owner { who, is_no_crime: random.below(2) == 0 }),
        rank: (random.below(3) == 0).then(|| random.integer_between(-3, 5)).filter(|&rank| rank != -1),
        global: (random.below(3) == 0).then(|| Link::new(GLOBAL)),
    }
}

const PERSON: FormId = FormId(0x900);
const ACTOR: FormId = FormId(0x901);
const GLOBAL: FormId = FormId(0x902);
const BASE_OF_ACTOR: FormId = FormId(0x903);

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_have_the_same_owner(seed: u32) {
        let game = alone();
        let forms = bases();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game);
        make(&game, Tag(*b"FACT"), PERSON);
        let actor = make(&game, PlacedPerson::TAG, ACTOR);
        write(actor, 0xe0, make(&game, Person::TAG, BASE_OF_ACTOR));
        make(&game, Tag(*b"GLOB"), GLOBAL);
        let [thing, other] = [(); 2].map(|()| both.add(random.below(BASES.len() as u32) as usize));
        for place in [thing, other] {
            let ownership = any_ownership(random);
            give(&game, both.list(place), &ownership);
            both.ours.extra.ownerships.insert(both.keys[place], ownership);
        }
        if random.below(2) == 0 {
            both.lead(thing, other, Vec3::ZERO, Vec3::ZERO, 0);
        }
        // The area of the thing, the cell, and the area of the cell.
        let zone = |random: &mut Random, id| {
            let owner = if random.below(2) == 0 { id } else { 0 };
            let rank = random.integer_between(-1, 3) as i8;
            let data = [&u32::to_le_bytes(owner)[..], &[0; 4], &rank.to_le_bytes(), &[0; 3]].concat();
            let field = [&b"DATA"[..], &[12, 0], &data].concat();
            let theirs = game.load_form(EncounterZone::TAG, 131, &field).address;
            let owner = FormId(owner).link();
            (EncounterZone { owner, owner_rank: rank, ..EncounterZone::default() }, theirs)
        };
        let set_zone = |list: Object, zone: Object| call!(game, 0x1_4009_01f0, fn(Object, Object), list, zone);
        let own_zone = (random.below(2) == 0).then(|| zone(random, 0x911));
        if let Some((_, theirs)) = own_zone {
            set_zone(both.list(thing), theirs);
        }
        let cell = (random.below(3) > 0).then(|| {
            const IS_ROOM: u16 = 1;
            let theirs = make(&game, Cell::TAG, FormId(0x920));
            write(theirs, 0x40, IS_ROOM);
            write(both.theirs[thing], 0xb8, theirs);
            let ownership = any_ownership(random);
            give(&game, read(theirs, 0x48), &ownership);
            let zone = (random.below(2) == 0).then(|| zone(random, 0x912));
            if let Some((_, zone)) = zone {
                set_zone(read(theirs, 0x48), zone);
            }
            (ownership, zone)
        });
        let cell_zone = cell.as_ref().and_then(|(_, zone)| Some(&zone.as_ref()?.0));
        let around = Around {
            zone: own_zone.as_ref().map(|(zone, _)| zone).or(cell_zone),
            cell: cell.as_ref().map(|(ownership, _)| ownership),
            cell_zone,
        };
        let same_owner = |both: &Both<'_>| {
            let (key, theirs) = (both.keys[thing], both.theirs[thing]);
            let ours = both.ours.owner(key, around, &forms).map(|who| match who {
                Who::Base(base) => base.id,
                Who::Actor(ACTOR) => BASE_OF_ACTOR,
                Who::Actor(other) => panic!("nobody gave anything to {other}"),
            });
            assert_eq!(ours, number_of(call!(game, 0x1_4047_eda0, fn(Object) -> Object, theirs)));
            let rank = call!(game, 0x1_4047_efb0, fn(Object) -> i32, theirs);
            assert_eq!(both.ours.owner_rank(key, around), rank);
            let global = number_of(call!(game, 0x1_4047_eed0, fn(Object) -> Object, theirs));
            assert_eq!(both.ours.owner_global(key, around).map(|global| global.id), global);
        };
        same_owner(&both);

        both.forget_changes();
        let owner = any_ownership(random).owner.map(|owner| owner.who);
        both.ours.set_owner(both.keys[thing], owner);
        let theirs = match owner {
            None => 0,
            Some(Who::Base(_)) => find_form(PERSON.0),
            Some(Who::Actor(_)) => find_form(ACTOR.0),
        };
        call!(game, 0x1_4047_f0e0, fn(Object, Object), both.theirs[thing], theirs);
        both.same_changes();
        same_owner(&both);
        for place in [thing, other] {
            let ours = both.ours.extra.ownerships[both.keys[place]].owner;
            let list = both.list(place);
            assert_eq!(ours.is_some(), call!(game, 0x1_4047_f0b0, fn(Object) -> bool, both.theirs[place]));
            let is_no_crime = call!(game, 0x1_4008_b100, fn(Object) -> bool, list);
            assert_eq!(ours.is_some_and(|owner| owner.is_no_crime), is_no_crime);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn doors_share_their_locks(seed: u32) {
        const DOOR: usize = 1;
        let game = alone();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game);
        for _ in 0..3 {
            both.add(DOOR);
        }
        for place in 0..3 {
            if let Some(to) = maybe(random, 3) {
                both.lead(place, to, Vec3::ZERO, Vec3::ZERO, 0);
            }
            if random.below(2) == 0 {
                both.add_lock(place, random.below(256) as u8, random.below(256) as u8);
            }
        }
        for _ in 0..6 {
            both.forget_changes();
            let place = random.below(3) as usize;
            let (key, theirs) = (both.keys[place], both.theirs[place]);
            let changed = match random.below(4) {
                0 => {
                    call!(game, 0x1_4047_fdc0, fn(Object), theirs);
                    both.ours.remove_lock(key);
                    None
                }
                1 => {
                    call!(game, 0x1_4047_ffe0, fn(Object), theirs);
                    Some(both.ours.set_locked(key, false))
                }
                _ => {
                    call!(game, 0x1_4048_0020, fn(Object), theirs);
                    Some(both.ours.set_locked(key, true))
                }
            };
            both.same_changes();
            if let Some(changed) = changed {
                let heard: Vec<_> = told().iter().filter(|(_, what)| what.is_none()).map(|&(id, _)| id).collect();
                let changed = changed.map(|key| both.ours.get(key).unwrap().id());
                assert_eq!(heard, Vec::from_iter(changed));
            }
            for place in 0..3 {
                let lock = call!(game, 0x1_4047_fee0, fn(Object) -> Object, both.theirs[place]);
                let theirs = (lock != 0).then(|| (read::<u8>(lock, 0), read::<u8>(lock, 0x10)));
                let ours = both.ours.lock(both.keys[place]);
                assert_eq!(ours.map(|lock| (lock.level, lock.flags)), theirs);
                assert!(ours.is_none_or(|lock| lock.is_locked() == (lock.flags & 1 != 0)));
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn doors_lead_to_the_same_places(seed: u32) {
        const DOOR: usize = 1;
        let game = alone();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game);
        for _ in 0..3 {
            let door = both.add(DOOR);
            if random.below(4) > 0 {
                let cell = FormId(0x920 + door as u32);
                write(both.theirs[door], 0xb8, make(&game, Cell::TAG, cell));
                both.ours.get_mut(both.keys[door]).unwrap().cell = Some(Link::new(cell));
            }
        }
        for place in 0..3 {
            if let Some(to) = maybe(random, 3) {
                let [position, angle] = [(); 2].map(|()| Vec3::from_array([(); 3].map(|()| random.between(-9.0, 9.0))));
                both.lead(place, to, position, angle, random.below(8) as u8);
            }
        }
        for place in 0..3 {
            let (key, theirs) = (both.keys[place], both.theirs[place]);
            let ours = both.ours.exit(key).unwrap_or_default();
            let position = call!(game, 0x1_4047_fc40, fn(Object) -> Object, theirs);
            let angle = call!(game, 0x1_4047_fc80, fn(Object) -> Object, theirs);
            assert_eq!([ours.0.to_array(), ours.1.to_array()], [position, angle].map(|place| read::<[f32; 3]>(place, 0)));
            let teleport = call!(game, 0x1_4008_aee0, fn(Object) -> Object, both.list(place));
            let door = both.ours.extra.doors.get(key);
            assert_eq!(door.is_some(), teleport != 0);
            let Some(door) = door else { continue };
            let cell = call!(game, 0x1_400d_ffb0, fn(Object) -> Object, teleport);
            assert_eq!(both.ours.cell_behind(key).map(|cell| cell.id), number_of(cell));
            let is = |flag| door.flags & flag != 0;
            assert_eq!(is(Door::IS_INSTANT), call!(game, 0x1_4034_2d60, fn(Object) -> bool, teleport));
            assert_eq!(is(Door::IS_RELATIVE), call!(game, 0x1_4034_2db0, fn(Object) -> bool, teleport));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn references_are_prepared_the_same(
        place in prop::array::uniform6(number_of_mod()),
        exit in prop::array::uniform6(number_of_mod()),
        turn in prop_oneof![-20.0_f32..20.0, number()],
        flags: u8,
        has_lock: bool,
        kind in 0_usize..2,
    ) {
        let game = alone();
        let [door, opening_door] = [1, BASES.len()];
        let mut both = Both::new(&game);
        let theirs = game.load_form(DoorBase::TAG, 131, &OPENS_BY_ITSELF).address;
        write(theirs, 0x14, base_id(opening_door).0);
        both.bases.push(theirs);
        let [here, other] = [both.add([door, opening_door][kind]), both.add(door)];
        let forms = bases();

        let parts = |numbers: [f32; 6]| {
            let (position, angle) = numbers.split_at(3);
            [position, angle].map(Vec3::from_slice)
        };
        let [position, mut angle] = parts(place);
        angle.z = turn;
        let mut record = Form::<PlacedObject> { id: Both::id(here), ..Form::default() };
        record.data.base = Some(Link::new(base_id([door, opening_door][kind])));
        record.data.position = position;
        record.data.angle = angle;
        record.data.lock = has_lock.then_some(placed::Lock { level: 5, key: None, flags: 1 });
        let [exit_position, exit_angle] = parts(exit);
        let teleport = Teleport {
            door: Some(Both::link(other)),
            position: exit_position,
            angle: exit_angle,
            flags,
            cell: None,
        };
        record.data.teleport = Some(Box::new(teleport));
        both.ours = References::default();
        let key = both.ours.place(&record, None, &forms).unwrap();

        let theirs = both.theirs[here];
        write(theirs, 0x10, 0_u32);
        write(theirs, 0xc0, [angle.to_array(), [0.0; 3]]);
        write(theirs, 0xd0, position.to_array());
        let list = both.list(here);
        let teleport = Box::leak(Box::new([0_u64; 5])).as_mut_ptr().expose_provenance();
        call!(game, 0x1_400d_fe90, fn(Object) -> Object, teleport);
        // The game keeps the number there until it has read all records.
        write(teleport, 8, Both::id(other).0);
        write(teleport, 0xc, exit);
        write(teleport, 0x24, flags);
        call!(game, 0x1_4008_63c0, fn(Object, Object) -> Object, list, teleport);
        if has_lock {
            let lock = call!(game, 0x1_4047_fd20, fn(Object) -> Object, theirs);
            write(lock, 0, 5_u8);
            write(lock, 0x10, 1_u8);
        }
        call!(game, 0x1_403e_d0f0, fn(Object), theirs);

        let bits = |vector: Vec3| vector.to_array().map(f32::to_bits);
        let ours = both.ours.get(key).unwrap();
        assert_eq!(bits(ours.position), read::<[u32; 3]>(theirs, 0xd0));
        assert_eq!(bits(ours.angle), read::<[u32; 3]>(theirs, 0xc0));
        assert_eq!(ours.scale.hundredths(), read::<u16>(theirs, 0x108));
        let lock = call!(game, 0x1_4047_fee0, fn(Object) -> Object, theirs);
        assert_eq!(both.ours.lock(key).is_some(), lock != 0);
        let door = &both.ours.extra.doors[key];
        let teleport = call!(game, 0x1_4008_aee0, fn(Object) -> Object, list);
        assert_eq!([bits(door.position), bits(door.angle)], read::<[[u32; 3]; 2]>(teleport, 0xc));
        assert_eq!(read::<u32>(teleport, 8), both.handle(other));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn references_have_the_same_links(seed: u32) {
        const THINGS: usize = 4;
        const KEYWORDS: [u32; 3] = [0, 0x930, 0x931];
        let game = alone();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game);
        for id in &KEYWORDS[1..] {
            make(&game, Keyword::TAG, FormId(*id));
        }
        for _ in 0..THINGS {
            both.add(0);
        }
        for _ in 0..20 {
            both.forget_changes();
            let place = random.below(THINGS as u32) as usize;
            let keyword = KEYWORDS[random.below(3) as usize];
            let to = maybe(random, THINGS);
            let object = to.map_or(0, |to| both.theirs[to]);
            call!(game, 0x1_4048_1020, fn(Object, Object, Object), both.theirs[place], object, find_form(keyword));
            both.ours.set_linked(both.keys[place], FormId(keyword).link(), to.map(Both::link));
            both.same_changes();
            for place in 0..THINGS {
                for keyword in KEYWORDS {
                    let theirs = both.theirs[place];
                    let theirs = call!(game, 0x1_4048_1000, fn(Object, Object) -> Object, theirs, find_form(keyword));
                    let ours = both.ours.linked(both.keys[place], FormId(keyword).link());
                    assert_eq!(ours.map(|link| link.id), number_of(theirs));
                }
                let children = call!(game, 0x1_4004_36a0, fn(Object, u8) -> Object, both.list(place), 0x51);
                let theirs = if children == 0 {
                    Vec::new()
                } else {
                    const IS_INSIDE: u32 = 1 << 31;
                    let is_inside = read::<u32>(children, 0x18) & IS_INSIDE != 0;
                    let items = if is_inside { children + 0x20 } else { read(children, 0x20) };
                    let count = read::<u32>(children, 0x30) as usize;
                    let read = |place| (number_of(read(items, place * 0x10)), read::<u32>(items, place * 0x10 + 8));
                    (0..count).map(read).collect()
                };
                let ours = both.ours.extra.links.children(Both::id(place)).iter().map(|link| {
                    let child = both.keys.iter().position(|&key| both.ours.key(link.child) == Some(key)).unwrap();
                    (link.keyword.map(|keyword| keyword.id), both.handle(child))
                });
                assert_eq!(ours.collect::<Vec<_>>(), theirs);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn references_come_and_go_with_the_same_ones(seed: u32) {
        const THINGS: usize = 6;
        let game = alone();
        let forms = Forms::default();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game);
        let mut records = Vec::new();
        for _ in 0..THINGS {
            both.add(0);
        }
        // Ours come again from records, one after another.
        both.ours = References::default();
        both.keys.clear();
        for (place, &theirs) in both.theirs.iter().enumerate() {
            // One more than there are, for what a plugin no longer has.
            let parent = maybe(random, THINGS + 1).map(Both::link);
            let parent = parent.map(|object| EnableParent { object, flags: random.below(8) as u8 });
            let mut record = Form::<PlacedObject> { id: Both::id(place), ..Form::default() };
            record.flags = if random.below(2) == 0 { Reference::DISABLED } else { 0 };
            record.data.enable_parent = parent;
            write(theirs, 0x10, record.flags);
            if let Some(EnableParent { object, flags }) = parent {
                // The game keeps the number there until it has read all records.
                let list = both.list(place);
                call!(game, 0x1_4008_bf90, fn(Object, &u32), list, &object.id.0);
                write(call!(game, 0x1_4004_36a0, fn(Object, u8) -> Object, list, 0x36), 0x18, flags);
            }
            records.push(record);
        }
        for (place, record) in records.iter().enumerate() {
            both.keys.push(both.ours.place(record, None, &forms).unwrap());
            // It looks for the others, follows its parent and lets others follow.
            call!(game, 0x1_403e_d0f0, fn(Object), both.theirs[place]);
        }
        for place in 0..THINGS {
            let list = both.list(place);
            let ours = both.ours.extra.enabling.parent(both.keys[place]);
            let parent = ours.and_then(|ours| (0..THINGS).find(|&place| Both::id(place) == ours.parent.id));
            let mut handle = 0_u32;
            call!(game, 0x1_4008_bef0, fn(Object, &mut u32) -> Object, list, &mut handle);
            assert_eq!(parent.map_or(0, |parent| both.handle(parent)), handle);
            let flags = ours.map_or(0, |ours| ours.flags);
            let is_opposite = call!(game, 0x1_4008_c080, fn(Object) -> bool, list);
            let pops_in = call!(game, 0x1_4008_c0f0, fn(Object) -> bool, list);
            let pops_out = call!(game, 0x1_4008_c160, fn(Object) -> bool, list);
            let names = [EnableLink::IS_OPPOSITE, EnableLink::POPS_IN, EnableLink::POPS_OUT];
            assert_eq!(names.map(|flag| flags & flag != 0), [is_opposite, pops_in, pops_out]);
        }
        let same_disabled = |both: &Both<'_>| {
            let ours = both.keys.iter().map(|&key| both.ours.get(key).unwrap().is_disabled());
            let theirs = both.theirs.iter().map(|&theirs| read::<u32>(theirs, 0x10) & Reference::DISABLED != 0);
            assert!(ours.eq(theirs));
        };
        same_disabled(&both);
        for _ in 0..8 {
            both.forget_changes();
            let place = random.below(THINGS as u32) as usize;
            let (key, theirs) = (both.keys[place], both.theirs[place]);
            let is_disabled = random.below(2) == 0;
            call!(game, 0x1_4015_4080, fn(Object, bool), theirs, is_disabled);
            call!(game, 0x1_4048_2090, fn(Object), theirs);
            both.ours.get_mut(key).unwrap().set_disabled(is_disabled);
            let changed = both.ours.update_enabled_with(key);
            same_disabled(&both);
            both.same_changes();
            let changed = changed.iter().map(|&key| both.ours.get(key).unwrap().id());
            let theirs: Vec<_> = told().iter().map(|&(id, _)| id).collect();
            let itself = theirs.len() - changed.len();
            assert!(changed.eq(theirs[itself..].iter().copied()));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn items_have_the_same_names(
        base in "[a-zA-Z<>.= ]{0,6}",
        title in "([a-c<>.= ]|<BaseName>|<basename[.]>|<BaseName[.]Name=b>|<A[.]B=C>){0,8}",
        written in prop::collection::vec("[a-zA-Z<>]{0,6}", 0..3),
        has_message: bool,
    ) {
        let title = has_message.then_some(&*title);
        assert_eq!(name_here(&base, title, &written), name_in_game(&base, title, &written));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn names_get_the_same_large_first_letters(base in "[a-zA-Z0-9]{1,6}", title in "[a-c ]{0,3}<BaseName[.]Cap>[a-c ]{0,3}") {
        assert_eq!(name_here(&base, Some(&title), &[]), name_in_game(&base, Some(&title), &[]));
    }
}

/// The last record of each reference, with its plugin and its cell.
type LastRecords<'a> = HashMap<FormId, (Record<'a>, &'a Plugin, Option<Link<Cell>>)>;

fn find_last<'a>(items: Items<'a>, plugin: &'a Plugin, cell: Option<Link<Cell>>, last: &mut LastRecords<'a>) {
    for item in items {
        match item.unwrap() {
            PluginItem::Record(record) if PLACED.contains(&record.tag) && record.flags & Record::IGNORED == 0 => {
                last.insert(plugin.form_id(record.id), (record, plugin, cell));
            }
            PluginItem::Record(_) => {}
            PluginItem::Group(group) => {
                let cell = match group.kind {
                    GroupKind::Cell(id) | GroupKind::CellPersistent(id) | GroupKind::CellTemporary(id) => {
                        Some(Link::new(plugin.form_id(id)))
                    }
                    _ => None,
                };
                find_last(group.items, plugin, cell, last);
            }
        }
    }
}

/// The records of what is placed in cells, of which the owner's plugins have some.
const PLACED: [Tag; 5] =
    [PlacedObject::TAG, PlacedPerson::TAG, PlacedGrenade::TAG, PlacedMissile::TAG, PlacedHazard::TAG];

/// Fields whose contents stay in the record, as nothing in the game changes them, or as a part of the game has to take
/// them over that comes later. `notes/2-extra-data.md` says which is which.
const IN_RECORD: [&[u8; 4]; 53] = [
    b"EDID", b"VMAD", b"XALP", b"XAPD", b"XAPR", b"XASP", b"XATP", b"XBSD", b"XCVL", b"XCVR", b"XEMI", b"XFVC",
    b"XHTW", b"XIS2", b"XLIB", b"XLIG", b"XLKT", b"XLYR", b"XMBO", b"XMBP", b"XMBR", b"XMSP", b"XNDP", b"XOCP",
    b"XORD", b"XPDD", b"XPOD", b"XPPA", b"XPRD", b"XPRM", b"XPTL", b"XRDO", b"XRFG", b"XRGB", b"XRGD", b"XRMR",
    b"XSPC", b"XTNM", b"XTRI", b"XWCN", b"XWCU", b"XWPG", b"XWPN", b"LNAM", b"MNAM", b"RCLR", b"XCZA", b"XCZC",
    b"XCZR", b"INAM", b"PDTO", b"XLRM", b"FULL",
];

/// The numbers of a field, as far as it is long enough, and zeros behind.
fn numbers(data: &[u8]) -> [u32; 8] {
    let mut numbers = [0; 8];
    for (number, bytes) in numbers.iter_mut().zip(data.chunks(4)) {
        let mut whole = [0; 4];
        whole[..bytes.len()].copy_from_slice(bytes);
        *number = u32::from_le_bytes(whole);
    }
    numbers
}

/// Checks that a reference has what a field of its record says. The bytes of the field are read here anew.
///
/// Gives whether it is a field that references take over.
fn has_field(ours: &References, key: ReferenceKey, field: &PlacedField<'_>, plugin: &Plugin) -> bool {
    let reference = ours.get(key).unwrap();
    let extra = &ours.extra;
    let item = extra.items.get(key);
    let role = || extra.roles.get(key).unwrap();
    let data = numbers(field.data);
    let id = |number: u32| if number == 0 { FormId(0) } else { plugin.form_id(number) };
    let is = |link: Option<FormId>, number: u32| {
        assert_eq!(link.unwrap_or(FormId(0)), id(number), "{} of {}", field.tag, reference.id());
    };
    let bits = |vector: Vec3| vector.to_array().map(f32::to_bits);
    match &field.tag.0 {
        b"NAME" => is(reference.base.map(|link| link.id), data[0]),
        b"DATA" => {
            assert_eq!(bits(reference.position), data[..3]);
            assert_eq!(bits(reference.angle)[..2], data[3..5]);
            let turns = (reference.angle.z - f32::from_bits(data[5])) / std::f32::consts::TAU;
            assert!((turns - turns.round()).abs() < 1e-5 && (0.0..6.3).contains(&reference.angle.z));
        }
        b"XSCL" => {
            let hundredths = f32::from_bits(data[0]) * 100.0;
            assert!((f32::from(reference.scale.hundredths()) - hundredths).abs() <= 0.5);
        }
        b"XACT" => assert_eq!(u32::from(reference.actions & !PlacedObject::IS_OPEN), data[0] & 0xf7),
        b"ONAM" => assert_ne!(reference.actions & PlacedObject::IS_OPEN, 0),
        b"XCNT" => assert_eq!(ours.count(key), data[0].max(1) as i16),
        b"XHLT" => assert_eq!(item.and_then(Item::health).unwrap_or(1.0).to_bits(), data[0]),
        b"XAMC" => assert_eq!(item.and_then(|item| item.rounds).unwrap_or(0), data[0]),
        b"XRDS" => assert_eq!(extra.radii.get(key).map_or(0, |radius| radius.to_bits()), data[0]),
        b"XOWN" => {
            let owner = extra.ownerships.get(key).and_then(|ownership| ownership.owner);
            let expected = match data[1] {
                0 => id(data[0]).link().map(Who::Base),
                actor => Some(Who::Actor(FormId(actor))),
            };
            assert_eq!(owner.map(|owner| owner.who), expected);
            assert!(owner.is_none_or(|owner| owner.is_no_crime == (data[2] & 0xff != 0)));
        }
        b"XRNK" => assert_eq!(extra.ownerships.get(key).and_then(|owner| owner.rank).unwrap_or(-1), data[0] as i32),
        b"XLOC" => {
            // A door that opens by itself has none.
            let Some(lock) = extra.locks.get(key) else { return true };
            assert_eq!((u32::from(lock.level), u32::from(lock.flags)), (data[0] & 0xff, data[2] & 0xff | 1));
            is(lock.key.map(|link| link.id), data[1]);
        }
        b"XTEL" => {
            let door = &extra.doors[key];
            is(door.other.map(|link| link.id), data[0]);
            assert_eq!([bits(door.position), bits(door.angle)].as_flattened(), &data[1..7]);
            assert_eq!(u32::from(door.flags), data[7] & 0xff);
            is(door.cell.map(|link| link.id), numbers(field.data.get(32..).unwrap_or_default())[0]);
        }
        b"XLKR" => {
            let [keyword, object] = if field.data.len() == 4 { [0, data[0]] } else { [data[0], data[1]] };
            let object = id(object).link();
            let keyword = id(keyword).link();
            assert_eq!(ours.linked(key, keyword), object);
            let child = LinkedChild { keyword, child: reference.id() };
            assert!(object.is_none_or(|object| extra.links.children(object.id).contains(&child)));
        }
        b"XLCM" => {
            const NONE: u32 = 4;
            // Of things, this stays in the record.
            let Some(actor) = ours.actor(key) else { return true };
            let choice = extra.actors.get(actor).and_then(|actor| actor.level_choice);
            assert_eq!(choice.unwrap_or(NONE), data[0]);
        }
        b"XLRT" => {
            let kinds = field.data.as_chunks().0.iter().map(|&kind| id(u32::from_le_bytes(kind)));
            assert!(kinds.filter(|&kind| kind != FormId(0)).all(|kind| role().kinds.contains(&Link::new(kind))));
        }
        b"XLCN" => is(role().location.map(|link| link.id), data[0]),
        b"XEZN" => is(role().encounter_zone.map(|link| link.id), data[0]),
        b"XESP" => {
            let parent = extra.enabling.parent(key);
            if parent.is_none() && data[0] != 0 {
                // The first one of two that are only there with each other.
                let other = extra.enabling.parent(ours.key(id(data[0])).unwrap()).unwrap();
                assert_eq!(other.parent.id, reference.id());
                return true;
            }
            is(parent.map(|parent| parent.parent.id), data[0]);
            assert_eq!(parent.map_or(0, |parent| u32::from(parent.flags)), data[1] & 0xff);
            let parent = ours.get(ours.key(id(data[0])).expect("a parent that exists")).unwrap();
            assert_eq!(reference.is_disabled(), parent.is_disabled() != (data[1] & 1 != 0));
        }
        b"XATR" => is(extra.attached_to.get(key).map(|link| link.id), data[0]),
        b"XPLK" => {
            let links = extra.power_links[key].iter();
            let links = links.map(|link| (link.object.map_or(FormId(0), |link| link.id), link.kind));
            assert!(links.into_iter().any(|link| link == (id(data[0]), data[1])));
        }
        b"XMRK" => assert!(extra.map_markers.contains_key(key)),
        b"FNAM" => {
            let flags = data[0] & 0xff;
            assert!([flags, flags & !u32::from(MapMarker::CAN_TRAVEL)].contains(&extra.map_markers[key].flags.into()));
        }
        // The picture of a marker, or the topic of somebody on patrol.
        b"TNAM" => assert!(field.data.len() == 2 || field.data.len() == 4),
        _ => return false,
    }
    true
}

#[test]
#[ignore = "needs the game's files"]
fn every_placed_reference_comes_into_the_world() {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let header = plugin::read(&data).unwrap().0;
        contents.insert(name.clone(), data);
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    let mut last = LastRecords::new();
    for plugin in order.plugins() {
        let data = &contents[&plugin.name];
        forms.load(plugin, data, None).unwrap();
        find_last(plugin::read(data).unwrap().1, plugin, None, &mut last);
    }
    let mut ids: Vec<_> = last.keys().copied().collect();
    ids.sort();

    fn place<const TAG: u32>(
        ours: &mut References,
        forms: &Forms,
        (record, plugin, cell): &(Record<'_>, &Plugin, Option<Link<Cell>>),
    ) -> ReferenceKey {
        let origin = Origin { plugin, texts: None };
        let (form, unread) = Form::<Placed<TAG>>::read(record, origin, None).unwrap();
        assert_eq!(unread, []);
        ours.place(&form, *cell, forms).unwrap()
    }
    let mut ours = References::default();
    let mut keys = Vec::new();
    for id in &ids {
        let record = &last[id];
        let key = match record.0.tag {
            PlacedObject::TAG => place::<{ u32::from_le_bytes(*b"REFR") }>(&mut ours, &forms, record),
            PlacedPerson::TAG => place::<{ u32::from_le_bytes(*b"ACHR") }>(&mut ours, &forms, record),
            PlacedGrenade::TAG => place::<{ u32::from_le_bytes(*b"PGRE") }>(&mut ours, &forms, record),
            PlacedMissile::TAG => place::<{ u32::from_le_bytes(*b"PMIS") }>(&mut ours, &forms, record),
            _ => place::<{ u32::from_le_bytes(*b"PHZD") }>(&mut ours, &forms, record),
        };
        keys.push(key);
    }

    let mut lost_fields = BTreeSet::new();
    let mut counts: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    for (id, &key) in ids.iter().zip(&keys) {
        let (record, plugin, cell) = &last[id];
        let reference = ours.get(key).unwrap();
        assert_eq!((reference.id(), reference.cell), (*id, *cell));
        assert_eq!(ours.actor(key).is_some(), record.tag == PlacedPerson::TAG);
        assert_eq!((reference.flags ^ record.flags) & !Reference::DISABLED, 0);
        assert!(reference.changes.difference(ReferenceChanges::FORM_FLAGS).is_empty());
        let data = record.data().unwrap();
        let mut tags = Vec::new();
        for field in Fields::new(&data).map(Result::unwrap) {
            let is_taken = has_field(&ours, key, &field, plugin);
            if !is_taken && !IN_RECORD.contains(&&field.tag.0) {
                lost_fields.insert(field.tag.to_string());
            }
            if !tags.contains(&field.tag) {
                tags.push(field.tag);
            }
        }
        let place = usize::from(record.tag == PlacedPerson::TAG);
        for tag in tags {
            counts.entry(tag.to_string()).or_default()[place] += 1;
        }
    }
    let doors: Vec<_> = keys.iter().filter(|&&key| ours.extra.doors.contains_key(key)).collect();
    let is_door = |key: ReferenceKey| {
        let base = ours.get(key).and_then(|other| other.base);
        base.and_then(|base| forms.type_of(base.id)) == Some(DoorBase::TAG)
    };
    let lost = doors.iter().filter(|&&&key| !ours.other_door(key).is_some_and(is_door)).count();
    println!("{} references, {} doors that lead somewhere, {lost} of them to nothing", keys.len(), doors.len());
    println!("fields, with how many objects and actors have them: {counts:?}");
    assert!(lost_fields.is_empty(), "nothing takes over {lost_fields:?}");
    assert!(keys.len() > 1_000_000 && lost == 0);
}
