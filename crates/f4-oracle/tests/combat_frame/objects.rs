//! Things that saves write once, and a whole fighter with such things.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        board::{CoverKey, SuppressionKey, keys},
        controller::{
            AimKey, AreaKey, Class, Entry, FightSettings, Fighter, GroupId, KeptKey, Loaded, Saved, SavedParts,
            SelectorKey, Stance, Thing, Things, ViewKey,
        },
    },
    packages::places::Space,
};
use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use proptest::prelude::*;
use slotmap::{Key, KeyData};

use super::{
    saves::{Forms, Loading, NEWEST, Names, Saving, cases, finders, prepare},
    stage::{Object, replaced, set_time},
};

/// What is in a thing here: a number, and another thing that it holds on to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Content {
    number: u32,
    other: Option<Thing>,
}

/// Our things. What kind each is stands in its number, as the game does not care.
#[derive(Default)]
struct Arena {
    contents: HashMap<Thing, Content>,
    created: u64,
}

/// The classes by kind.
const CLASSES: [&str; 7] = [
    "CombatAimController",
    "CombatViewControllerStandard",
    "CombatAreaStandard",
    "CombatTargetSelectorStandard",
    "CombatCoverLocation",
    "CombatPositionTracker",
    "CombatSuppressiveFireBehavior",
];

fn thing(kind: usize, index: u64) -> Thing {
    fn key<K: Key>(index: u64) -> K {
        KeyData::from_ffi((1 << 32) | (index + 1)).into()
    }
    match kind {
        0 => Thing::Aim(key::<AimKey>(index)),
        1 => Thing::View(key::<ViewKey>(index)),
        2 => Thing::Area(key::<AreaKey>(index)),
        3 => Thing::Selector(key::<SelectorKey>(index)),
        4 => Thing::Cover(key::<CoverKey>(index)),
        5 => Thing::Kept(key::<KeptKey>(index)),
        _ => Thing::Suppression(key::<SuppressionKey>(index)),
    }
}

fn kind(thing: Thing) -> usize {
    match thing {
        Thing::Aim(_) => 0,
        Thing::View(_) => 1,
        Thing::Area(_) => 2,
        Thing::Selector(_) => 3,
        Thing::Cover(_) => 4,
        Thing::Kept(_) => 5,
        Thing::Suppression(_) => 6,
        Thing::Path(_) | Thing::Cluster(_) | Thing::Request(_) => unreachable!("there are none here"),
    }
}

impl Things for Arena {
    fn id(&self, reference: ReferenceKey) -> FormId {
        Names.id(reference)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        Names.reference(id)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        Names.actor(id)
    }
    fn space(&self, id: FormId) -> Option<Space> {
        Names.space(id)
    }
    fn class(&self, thing: Thing) -> Class {
        Class::named(CLASSES[kind(thing)])
    }
    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        let Content { number, other } = self.contents[&thing];
        writer.bytes(number.to_le_bytes());
        saved.save(other, self, clock, writer);
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        let kind = CLASSES.iter().position(|&name| Class::named(name) == class)?;
        self.created += 1;
        let thing = thing(kind, 100 + self.created);
        self.contents.insert(thing, Content::default());
        Some(thing)
    }
    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        let number = reader.read()?;
        // It has to be there already if the other one holds on to it in turn.
        self.contents.get_mut(&thing).unwrap().number = number;
        let other = loaded.load(self, clock, reader)?;
        self.contents.get_mut(&thing).unwrap().other = other;
        Ok(())
    }
}

/// What a fighter knows of weapons is a single number here.
const WEAPONS: u32 = 0x1234_5678;

impl SavedParts for Arena {
    fn save_weapons(&self, _: &mut Saved, _: Clock, writer: &mut Writer<'_>) {
        writer.bytes(WEAPONS.to_le_bytes());
    }
    fn load_weapons(&mut self, _: &mut Loaded, _: Clock, reader: &mut Reader<'_>) -> Result<()> {
        assert_eq!(reader.read::<u32>()?, WEAPONS);
        Ok(())
    }
}

/// Where the fields of a thing are in the game's memory here. Real ones have others, and nobody looks at them.
mod field {
    pub const COUNT: usize = 8;
    pub const NUMBER: usize = 0x40;
    pub const OTHER: usize = 0x48;
    pub const CLASS: usize = 0x50;
}
const THING_SIZE: usize = 0x80;

type Save = unsafe extern "win64" fn(*mut Saving, usize);
type Load = unsafe extern "win64" fn(*mut Loading<'static>) -> usize;

/// `CombatObjectT::Save` and `Load` for things of one fighter, and for those of several. Then for a mention of those.
const SAVE: [usize; 3] = [0x1_4108_bbf0, 0x1_4108_bd10, 0x1_4108_bf90];
const LOAD: [usize; 3] = [0x1_4108_b190, 0x1_4108_b310, 0x1_4108_b720];

unsafe fn save_theirs(how: usize, buffer: *mut Saving, thing: usize) {
    // SAFETY: the caller vouches for both, and the constants for the functions.
    unsafe { std::mem::transmute::<usize, Save>(SAVE[how])(buffer, thing) };
}

unsafe fn load_theirs(how: usize, buffer: *mut Loading<'static>) -> usize {
    // SAFETY: as above.
    unsafe { std::mem::transmute::<usize, Load>(LOAD[how])(buffer) }
}

unsafe extern "win64" fn class_of(thing: usize) -> u32 {
    // SAFETY: the game gives back what it got.
    unsafe { *((thing + field::CLASS) as *const u32) }
}

unsafe extern "win64" fn save_thing(thing: usize, buffer: *mut Saving) {
    // SAFETY: as above.
    unsafe {
        (*buffer).push(&(*((thing + field::NUMBER) as *const u32)).to_le_bytes());
        save_theirs(0, buffer, *((thing + field::OTHER) as *const usize));
    }
}

unsafe extern "win64" fn load_thing(thing: usize, buffer: *mut Loading<'static>) {
    // SAFETY: as above.
    unsafe {
        *((thing + field::NUMBER) as *mut u32) = u32::from_le_bytes((*buffer).take());
        *((thing + field::OTHER) as *mut usize) = load_theirs(0, buffer);
    }
}

/// Makes things for the game. `class` is the class whose creator was asked.
unsafe extern "win64" fn create(creator: *const Creator) -> usize {
    // SAFETY: the game asks the creator that it found.
    let class = unsafe { (*creator).class };
    let thing = their_thing(class, 0);
    let address = thing.address();
    CREATED.lock().unwrap_or_else(PoisonError::into_inner).push(Shared(thing));
    address
}

struct Shared(#[expect(dead_code, reason = "it only has to stay")] Object);
// SAFETY: one test at a time has the game.
unsafe impl Send for Shared {}
static CREATED: Mutex<Vec<Shared>> = Mutex::new(Vec::new());

fn their_thing(class: u32, number: u32) -> Object {
    let mut functions: Box<[*const c_void; 0x20]> = Box::new([nothing as *const c_void; 0x20]);
    functions[2] = class_of as *const c_void;
    functions[3] = save_thing as *const c_void;
    functions[4] = load_thing as *const c_void;
    let mut thing = Object::new(THING_SIZE);
    thing.set(0, Box::leak(functions).as_ptr());
    thing.set(field::COUNT, 1000_u32);
    thing.set(field::NUMBER, number);
    thing.set(field::CLASS, class);
    thing
}

extern "win64" fn nothing() {}

#[repr(C)]
struct Creator {
    functions: *const [*const c_void; 2],
    class: u32,
}

/// An entry of the game's hash tables.
#[repr(C)]
struct TableEntry {
    key: u32,
    creator: *const Creator,
    next: usize,
}

/// A table of creators with a single place, in which all stand one behind the other.
static FACTORY: Mutex<usize> = Mutex::new(0);

extern "win64" fn factory() -> usize {
    *FACTORY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn make_factory() {
    const END: usize = 8;
    let functions: &'static [*const c_void; 2] = Box::leak(Box::new([ptr::null(), create as *const c_void]));
    let mut next = END;
    for name in CLASSES {
        let class = Class::named(name).0;
        let creator = Box::leak(Box::new(Creator { functions, class }));
        next = ptr::from_mut(Box::leak(Box::new(TableEntry { key: class, creator, next }))) as usize;
    }
    let mut table = Object::new(0x3040);
    table.set(0xc, 1_u32);
    table.set(0x18, END);
    table.set(0x3020, next);
    *FACTORY.lock().unwrap_or_else(PoisonError::into_inner) = table.address();
    std::mem::forget(table);
}

/// The game's lists of what was written or read: for one fighter, and for a whole save.
struct Managers(#[expect(dead_code, reason = "they only have to stay")] [Object; 2]);

impl Managers {
    fn new(game: &Game) -> Self {
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        const SHARED: usize = 0x1_45a7_3640;
        const OWN: usize = 0x8e8;

        let mut managers = [Object::new(0x40), Object::new(0x40)];
        let [own, shared] = &mut managers;
        own.set(0x18, END);
        // This one has a table of functions in front.
        shared.set(8 + 0x18, END);
        // SAFETY: a variable of the thread and a pointer in the image.
        unsafe {
            *game.thread_local::<usize>(OWN) = own.address();
            *game.global::<usize>(SHARED) = shared.address();
        }
        Self(managers)
    }
}

/// Things on both sides with the same contents.
struct Both {
    ours: Arena,
    things: Vec<Thing>,
    theirs: Vec<Object>,
}

impl Both {
    fn new(random: &mut Random, kinds: &[usize]) -> Self {
        let things: Vec<_> = (0..).zip(kinds).map(|(index, &kind)| thing(kind, index)).collect();
        let mut ours = Arena::default();
        let mut theirs: Vec<_> = things
            .iter()
            .map(|&thing| {
                let number = random.number();
                ours.contents.insert(thing, Content { number, other: None });
                their_thing(ours.class(thing).0, number)
            })
            .collect();
        for index in 0..things.len() {
            // Only things of one fighter are held on to, and some hold on to each other.
            let other = random.below(things.len() as u32 * 2) as usize;
            if let Some(&other_thing) = things.get(other).filter(|&&thing| kind(thing) < 6) {
                ours.contents.get_mut(&things[index]).unwrap().other = Some(other_thing);
                let address = theirs[other].address();
                theirs[index].set(field::OTHER, address);
            }
        }
        Self { ours, things, theirs }
    }
}

/// What one sees who follows things from each of these: their kinds, numbers, and which ones are the same.
fn seen(starts: &[Option<Thing>], arena: &Arena) -> Vec<(usize, u32, usize)> {
    let mut known: Vec<Thing> = Vec::new();
    let mut seen = Vec::new();
    for &start in starts {
        let mut next = start;
        let mut is_new = true;
        while let Some(thing) = next.filter(|_| is_new) {
            let place = known.iter().position(|&other| other == thing);
            is_new = place.is_none();
            let place = place.unwrap_or_else(|| {
                known.push(thing);
                known.len() - 1
            });
            seen.push((kind(thing), arena.contents[&thing].number, place));
            next = arena.contents[&thing].other;
        }
        seen.push((9, 0, 0));
    }
    seen
}

/// The same for the game.
fn seen_by_game(starts: &[usize]) -> Vec<(usize, u32, usize)> {
    let mut known: Vec<usize> = Vec::new();
    let mut seen = Vec::new();
    for &start in starts {
        let mut next = start;
        let mut is_new = true;
        while next != 0 && is_new {
            let place = known.iter().position(|&other| other == next);
            is_new = place.is_none();
            let place = place.unwrap_or_else(|| {
                known.push(next);
                known.len() - 1
            });
            // SAFETY: things that were made here, and live as long as the test.
            let (class, number, other) = unsafe {
                (class_of(next), *((next + field::NUMBER) as *const u32), *((next + field::OTHER) as *const usize))
            };
            let kind = CLASSES.iter().position(|&name| Class::named(name).0 == class).unwrap();
            seen.push((kind, number, place));
            next = other;
        }
        seen.push((9, 0, 0));
    }
    seen
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_are_written_once(seed: u32, count in 1_usize..6, mentions in 0_usize..10) {
        let mut game = game();
        prepare(&mut game);
        make_factory();
        let clock = Clock::default();
        let mut random = Random::new(seed);
        let kinds: Vec<_> = (0..count).map(|_| random.below(7) as usize).collect();
        let both = Both::new(&mut random, &kinds);
        // Which thing is written, or none, and how.
        let order: Vec<_> = (0..mentions)
            .map(|_| {
                let index = random.below(count as u32 + 1) as usize;
                let is_shared = kinds.get(index) == Some(&6);
                (index, if is_shared { 1 + random.below(2) as usize } else { 0 })
            })
            .collect();

        let managers = Managers::new(&game);
        let mut buffer = Saving::new();
        for &(index, how) in &order {
            // SAFETY: a buffer, and a thing of ours or none.
            unsafe { save_theirs(how, &mut buffer, both.theirs.get(index).map_or(0, Object::address)) };
        }
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        let mut saved = Saved::default();
        for &(index, how) in &order {
            let thing = both.things.get(index).copied();
            if how == 2 {
                saved.save_mention(thing, &both.ours, &mut writer);
            } else {
                saved.save(thing, &both.ours, clock, &mut writer);
            }
        }
        let data = writer.finish();
        prop_assert_eq!(data.len(), buffer.written().len());

        // What a mention names may never have been written. Then it has nothing in it.
        let starts: Vec<_> = order.iter().map(|&(index, _)| both.things.get(index).copied()).collect();
        let is_whole = |thing: &Option<Thing>| {
            thing.is_none_or(|thing| {
                let index = both.things.iter().position(|&other| other == thing).unwrap();
                kinds[index] != 6 || order.contains(&(index, 1))
            })
        };
        let whole: Vec<_> = starts.iter().enumerate().filter(|(_, start)| is_whole(start)).map(|(at, _)| at).collect();
        let expected = seen(&whole.iter().map(|&at| starts[at]).collect::<Vec<_>>(), &both.ours);

        // Ours reads what the game wrote.
        let mut arena = Arena::default();
        let mut loaded = Loaded::default();
        let mut reader = Reader::new(buffer.written(), &forms, NEWEST);
        let mut read = Vec::new();
        for &(index, how) in &order {
            read.push(match (how, both.things.get(index)) {
                (1, _) => loaded.load_shared(&mut arena, clock, &mut reader).unwrap(),
                (2, _) => loaded.load_mention(&mut arena, &mut reader).unwrap(),
                _ => loaded.load(&mut arena, clock, &mut reader).unwrap(),
            });
        }
        reader.finish().unwrap();
        prop_assert_eq!(seen(&whole.iter().map(|&at| read[at]).collect::<Vec<_>>(), &arena), expected.clone());

        // The game reads what ours wrote.
        drop(managers);
        let _managers = Managers::new(&game);
        let data: &'static [u8] = data.leak();
        let mut buffer = Loading::new(data, NEWEST);
        // SAFETY: as above, and a stand-in for the game's table of classes.
        let read: Vec<_> = unsafe {
            replaced(&mut game, &[(0x1_4087_9650, factory as *const c_void)], || {
                order.iter().map(|&(_, how)| load_theirs(how, &mut buffer)).collect()
            })
        };
        prop_assert_eq!(buffer.position as usize, data.len());
        prop_assert_eq!(seen_by_game(&whole.iter().map(|&at| read[at]).collect::<Vec<_>>()), expected);

        // Two fighters only have the same thing if it can be shared.
        let thing = both.things[0];
        let (mut saved, mut loaded) = (Saved::default(), Loaded::default());
        let mut writer = Writer::new(&mut forms);
        saved.save(Some(thing), &both.ours, clock, &mut writer);
        saved.next_fighter();
        saved.save(Some(thing), &both.ours, clock, &mut writer);
        let data = writer.finish();
        let mut reader = Reader::new(&data, &forms, NEWEST);
        let is_shared = kinds[0] == 6;
        let mut load = || {
            loaded.next_fighter();
            if is_shared {
                loaded.load_shared(&mut arena, clock, &mut reader).unwrap()
            } else {
                loaded.load(&mut arena, clock, &mut reader).unwrap()
            }
        };
        let [first, second] = [load(), load()];
        reader.finish().unwrap();
        prop_assert!(first.is_some());
        prop_assert_eq!(first == second, is_shared);

        // The numbers of things that are not shared only count for one fighter.
        let mut writer = Writer::new(&mut forms);
        Saved::default().save(Some(thing), &both.ours, clock, &mut writer);
        let data = writer.finish();
        let mut load = || {
            loaded.next_fighter();
            let mut reader = Reader::new(&data, &forms, NEWEST);
            if is_shared {
                loaded.load_shared(&mut arena, clock, &mut reader).unwrap()
            } else {
                loaded.load(&mut arena, clock, &mut reader).unwrap()
            }
        };
        let [first, second] = [load(), load()];
        prop_assert_eq!(first == second, is_shared);

        // The game crashes for a class that there is not. Here that is an error.
        let mut unknown = 3_u64.to_le_bytes().to_vec();
        unknown.extend(Class::named("CombatNothing").0.to_le_bytes());
        let mut reader = Reader::new(&unknown, &forms, NEWEST);
        prop_assert!(Loaded::default().load(&mut Arena::default(), clock, &mut reader).is_err());
    }

    /// A whole fighter, but for what belongs to other parts.
    #[test]
    #[ignore = "needs the game's executable"]
    fn fighters_in_saves(seed: u32, counts in [0_usize..3, 0_usize..3, 0_usize..3, 0_usize..3, 0_usize..3, 0_usize..2, 0_usize..2]) {
        type SaveFighter = unsafe extern "win64" fn(usize, *mut Saving);
        type LoadFighter = unsafe extern "win64" fn(usize, *mut Loading<'static>);

        let mut game = game();
        prepare(&mut game);
        make_factory();
        let clock = set_time(&game, 50.0);
        let mut random = Random::new(seed);
        let _forms = Forms::new(&game);

        // Aims, views, areas, selectors, what else is kept, and what the board can hold.
        let kinds: Vec<_> =
            [0, 1, 2, 3, 5, 4, 6].into_iter().zip(counts).flat_map(|(kind, count)| vec![kind; count]).collect();
        let both = Both::new(&mut random, &kinds);
        let entry = Entry { stance: Stance::Crouched, is_ignoring_combat: seed % 2 == 0, can_tunnel: seed % 3 == 0 };
        let actor = Names.actor(FormId(0x101)).unwrap();
        let group = GroupId(random.number());
        let mut fighter = Fighter::new(actor, group, entry, &FightSettings::default(), &mut random, clock);
        for &thing in &both.things {
            match thing {
                Thing::Aim(aim) => fighter.aims.add(aim),
                Thing::View(view) => fighter.views.add(view),
                Thing::Area(area) => fighter.areas.add(area),
                Thing::Selector(selector) => fighter.selectors.add(selector),
                Thing::Cover(cover) => fighter.board.set(keys::COVER, Some(cover)),
                Thing::Suppression(suppression) => fighter.board.set(keys::SUPPRESSION, Some(suppression)),
                _ => {}
            }
            // Things that look around are in both lists.
            if matches!(thing, Thing::Kept(_) | Thing::View(_)) {
                fighter.kept.push(thing);
            }
        }
        fighter.aims.choose(|_| Some(1));
        fighter.areas.choose(|area| Some(area.data().as_ffi() as u32));
        fighter.default_selector = fighter.selectors.all().last().copied();
        fighter.walk_seconds = random.unit();
        fighter.must_stop = random.below(2) == 0;
        let tree = Name::new("Flight");
        let _ = fighter.set_own_tree(Name::new("Movement"), tree);

        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        fighter.save(&both.ours, &mut Saved::default(), clock, &mut writer);
        let ours: &'static [u8] = writer.finish().leak();

        // The game reads it, and writes it again.
        let managers = Managers::new(&game);
        let mut memory = Object::new(0x190);
        let parts = [Object::new(0xc0), Object::new(0x200), Object::new(0x50), Object::new(0x100)];
        let pointer = ptr::from_ref(&*game);
        let mut theirs = Saving::new();
        let mut buffer = Loading::new(ours, NEWEST);
        let mut stand_ins = finders();
        stand_ins.extend([
            (0x1_4087_9650, factory as *const c_void), (0x1_4102_3410, nothing as _),
            (0x1_4103_fc60, save_weapons as _), (0x1_4104_00f0, load_weapons as _),
            (0x1_410c_03c0, nothing as _), (0x1_410c_0570, nothing as _), (0x1_4108_6e90, group_by_id as _),
            (0x1_410c_a080, tree_by_name as _), (0x1_408a_95c0, factory as _),
        ]);
        // SAFETY: the constructors of the parts, and `SaveGame` and `LoadGame` of `CombatController`, with stand-ins for
        // what belongs to others.
        unsafe {
            replaced(&mut game, &stand_ins, || {
                let game = &*pointer;
                make_controller(game, &mut memory, &parts);
                game.function::<LoadFighter>(0x1_4089_f5c0)(memory.address(), &mut buffer);
                // The lists for writing are not those for reading.
                let _managers = Managers::new(game);
                game.function::<SaveFighter>(0x1_4089_efb0)(memory.address(), &mut theirs);
            });
        }
        drop(managers);
        prop_assert_eq!(buffer.position as usize, ours.len());
        prop_assert_eq!(theirs.written().len(), ours.len());

        // Ours reads what the game wrote, and writes the same as at first. New things have new numbers in the same order.
        let mut arena = Arena::default();
        let mut reader = Reader::new(theirs.written(), &forms, NEWEST);
        let mut again = Fighter::load(actor, &mut arena, &mut Loaded::default(), clock, &mut reader).unwrap();
        reader.finish().unwrap();
        prop_assert_eq!(again.own_tree(Name::new("movement")), Some(tree));
        prop_assert_eq!(again.group, group);
        // The game writes the values of the board in the order of its hash table.
        let read = std::mem::take(&mut again.board);
        again.board.flags = read.flags;
        again.board.set(keys::SAY_TAUNT, read.value(keys::SAY_TAUNT));
        if let Some(&cover) = read.get(keys::COVER) {
            again.board.set(keys::COVER, cover);
        }
        if let Some(&suppression) = read.get(keys::SUPPRESSION) {
            again.board.set(keys::SUPPRESSION, suppression);
        }
        let mut writer = Writer::new(&mut forms);
        again.save(&arena, &mut Saved::default(), clock, &mut writer);
        prop_assert_eq!(writer.finish(), ours);
    }
}

unsafe extern "win64" fn save_weapons(_weapons: usize, buffer: *mut Saving) {
    // SAFETY: the game gives its buffer.
    unsafe { (*buffer).push(&WEAPONS.to_le_bytes()) };
}
unsafe extern "win64" fn load_weapons(_weapons: usize, buffer: *mut Loading<'static>) {
    // SAFETY: as above.
    assert_eq!(u32::from_le_bytes(unsafe { (*buffer).take() }), WEAPONS);
}

/// The number of the group that the game looked for, so that it can write it again.
static GROUP: Mutex<[u32; 2]> = Mutex::new([0; 2]);

extern "win64" fn group_by_id(_fights: usize, id: u32) -> *const u32 {
    let mut group = GROUP.lock().unwrap_or_else(PoisonError::into_inner);
    group[0] = id;
    group.as_ptr()
}

/// A tree with a name, as the game has it: functions, the name, the first node.
extern "win64" fn tree_by_name(_trees: usize, name: *const usize) -> *const [usize; 3] {
    // SAFETY: the name is a pointer to an entry that stays as long as somebody has it, and here somebody always does.
    let name = unsafe { *name };
    Box::leak(Box::new([0, name, 0]))
}

unsafe fn make_controller(game: &Game, memory: &mut Object, parts: &[Object; 4]) {
    type Make = unsafe extern "win64" fn(usize, usize);
    /// Where the end of each list in a hash table points to.
    const END: usize = 0x1_4378_9d2c;

    memory.set(0x40, 1_usize);
    for (offset, part) in [0x48, 0x50, 0x58, 0x60].into_iter().zip(parts) {
        memory.set(offset, part.address());
    }
    // The table of trees that the fighter has for themselves.
    memory.set(0x140 + 0x18, END);
    // SAFETY: the constructors of `CombatState` and `CombatBlackboard`.
    unsafe {
        game.function::<Make>(0x1_4108_c6b0)(parts[0].address(), memory.address());
        game.function::<Make>(0x1_4100_1430)(parts[2].address(), 0);
    }
}

/// Every class that the game can make has a name that gives its number, as long as its name is not put together.
#[test]
#[ignore = "needs the game's executable"]
fn classes_have_the_numbers_of_their_names() {
    let game = game();
    // SAFETY: the table of creators, and the function that looks for one.
    unsafe {
        let factory = game.function::<unsafe extern "win64" fn() -> usize>(0x1_4087_9650)();
        let find = game.function::<unsafe extern "win64" fn(usize, &u32) -> usize>(0x1_4108_ad60);
        for name in Class::NAMES {
            assert_ne!(find(factory, &Class::named(name).0), 0, "{name}");
        }
        assert_eq!(find(factory, &Class::named("CombatPath").0), 0);
        let [room, free] = *((factory + 0xc) as *const [u32; 2]);
        println!("{} classes, {} of them with a simple name", room - free, Class::NAMES.len());
    }
}
