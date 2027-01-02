//! Containers and people who get things, give them away, and are filled from their records.
//!
//! The game's own functions of a reference do this. What they ask of the rest of the game is replaced: chance, so that
//! both get the same parts and the same from leveled lists, and events, which are written down.

use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    draw::{Conditions, Taken},
    equipment::{Ammo, Armor, Weapon},
    faction::Faction,
    furnishing::Container,
    global::Global,
    instance::Assembly,
    item::{ContainedItem, Contents, MiscItem, Ownership as Owned},
    leveled::LeveledItem,
    list::Outfit,
    person::Person,
};
use f4_gameplay::inventory::{
    Inventory, Marks, Particulars, Wearing,
    filling::{Source, is_filled_at_once},
    moving::{CAPS, Delivery, Event, Exchange, Holder, HolderKind, Moved, Reason, Removal, Supply},
    stack::UniqueNumber,
};
use f4_oracle::game::{Game, game};
use f4_world::ownership::{Owner, Who};
use proptest::prelude::*;

use super::{
    Extras, FORMS, Listed, Made, Object, SLOT, any_part, any_particulars, extras_here, extras_there, few_cases, field,
    find_form, has_calculated, known, list_here, list_there, load, make_particulars, nothing, read, write,
};

const WHOLE: FormId = FormId(0x910);
const LABELED: FormId = FormId(0x911);
/// A weapon that is put together from parts, and brings ammunition.
const BUILT: FormId = FormId(0x912);
const ARMOR: FormId = FormId(0x913);
const AMMO: FormId = FormId(0x914);
/// Something that there is only once.
const SINGLE: FormId = FormId(0x915);
const LISTS: [FormId; 3] = [FormId(0x920), FormId(0x921), FormId(0x922)];
const OWNERS: [FormId; 2] = [FormId(0x923), FormId(0x924)];
const GLOBAL: FormId = FormId(0x925);
/// For the day and for the night.
const OUTFITS: [FormId; 2] = [FormId(0x926), FormId(0x92a)];
/// What the outfits have. Of a list, one piece is chosen.
const PIECES: [[FormId; 3]; 2] = [[ARMOR, LISTS[1], ARMOR], [SINGLE, ARMOR, LABELED]];
const CHEST: FormId = FormId(0x927);
const SOMEBODY: FormId = FormId(0x928);
const LABEL: FormId = FormId(0x929);

const THINGS: [FormId; 7] = [WHOLE, LABELED, BUILT, ARMOR, AMMO, SINGLE, CAPS];

const IS_UNIQUE: u32 = 1 << 22;

/// The forms, with the flags and the fields of their records.
fn records() -> Vec<Made> {
    let links = |ids: &[FormId]| ids.iter().flat_map(|id| id.0.to_le_bytes()).collect::<Vec<u8>>();
    let label = [field(b"KSIZ", &1_u32.to_le_bytes()), field(b"KWDA", &links(&[LABEL]))].concat();
    // A single template without parts: counts, levels, parent, default, labels, tiers.
    let template = [&[0; 12][..], &[0xff, 0xff, 1, 0, 0, 0]].concat();
    let built = [
        field(b"OBTE", &1_u32.to_le_bytes()),
        field(b"OBTS", &template),
        field(b"STOP", &[]),
        field(b"LNAM", &links(&[LISTS[2]])),
    ];
    let armor = [100_u32.to_le_bytes(), 2.0_f32.to_le_bytes(), 50_u32.to_le_bytes()].concat();
    let others = FORMS.iter().map(|&(tag, id, flags)| (tag, id, flags, vec![]));
    let own = [
        (MiscItem::TAG, WHOLE, 0, vec![]),
        (MiscItem::TAG, LABELED, 0, label),
        (MiscItem::TAG, SINGLE, IS_UNIQUE, vec![]),
        (MiscItem::TAG, CAPS, 0, vec![]),
        (Weapon::TAG, BUILT, 0, built.concat()),
        (Armor::TAG, ARMOR, 0, field(b"DATA", &armor)),
        (Ammo::TAG, AMMO, 0, vec![]),
        (LeveledItem::TAG, LISTS[0], 0, vec![]),
        (LeveledItem::TAG, LISTS[1], 0, vec![]),
        (LeveledItem::TAG, LISTS[2], 0, vec![]),
        (Person::TAG, OWNERS[0], 0, vec![]),
        (Faction::TAG, OWNERS[1], 0, vec![]),
        (Global::TAG, GLOBAL, 0, vec![]),
        (Outfit::TAG, OUTFITS[0], 0, field(b"INAM", &links(&PIECES[0]))),
        (Outfit::TAG, OUTFITS[1], 0, field(b"INAM", &links(&PIECES[1]))),
        (Container::TAG, CHEST, 0, vec![]),
        (Person::TAG, SOMEBODY, 0, vec![]),
        (Tag(*b"KYWD"), LABEL, 0, vec![]),
    ];
    others.chain(own).map(|(tag, id, flags, data)| (tag, id, flags, 131, data)).collect()
}

fn forms() -> &'static Forms {
    static FORMS: OnceLock<Forms> = OnceLock::new();
    FORMS.get_or_init(|| load(&records()))
}

/// What chance gives, for both the same, and what they asked it for.
#[derive(Default)]
struct Chance {
    assemblies: VecDeque<(Assembly, Object)>,
    drawn: VecDeque<Vec<Drawn>>,
    asked: Vec<(FormId, u16, u16)>,
}

/// Something from a leveled list.
#[derive(Clone, Debug)]
struct Drawn {
    object: FormId,
    title: Option<&'static str>,
    count: i32,
    owned: Owned,
}

static CHANCE: Mutex<Chance> =
    Mutex::new(Chance { assemblies: VecDeque::new(), drawn: VecDeque::new(), asked: Vec::new() });
/// What the game told others.
static TOLD: Mutex<Vec<Event>> = Mutex::new(Vec::new());
/// What the game put into the world.
static DROPPED: Mutex<Vec<(FormId, u32, Extras)>> = Mutex::new(Vec::new());
/// The reference that is made for what somebody drops.
static LYING: Mutex<Object> = Mutex::new(0);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same chance for ours.
struct Ours {
    assemblies: VecDeque<Assembly>,
    drawn: VecDeque<Vec<Drawn>>,
    asked: Vec<(FormId, u16, u16)>,
}

impl Supply for Ours {
    fn assemble(&mut self, object: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        (object == BUILT).then(|| self.assemblies.pop_front().unwrap())
    }

    fn draw(&mut self, list: FormId, level: u16, count: u16) -> Vec<Taken<'_>> {
        self.asked.push((list, level, count));
        let drawn = self.drawn.pop_front().unwrap().into_iter();
        let taken = drawn.map(|Drawn { object, title, count, owned }| Taken {
            form: object,
            title,
            count,
            ownership: owned,
            conditions: Conditions::default(),
        });
        taken.collect()
    }
}

/// Calls a function of the game from a stand-in. The game is at the same place in all tests.
macro_rules! from_inside {
    ($address:literal, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the game is loaded at the addresses that it was built for, as it calls this. The signature was compared
        // with what the original's callers pass.
        unsafe {
            std::mem::transmute::<*const c_void, unsafe extern "win64" fn($($type),*) $(-> $result)?>(
                std::ptr::with_exposed_provenance::<c_void>($address),
            )($($argument),*)
        }
    };
}

/// The kind of extra data for parts.
const PARTS: u8 = 0x35;

/// Stands in for `BGSMod::Template::Items::CreateInstanceDataForObjectAndExtra`.
extern "win64" fn assemble(object: Object, list: Object, _filter: Object, _is_default: bool) -> bool {
    let has_parts = from_inside!(0x1_4008_0710, fn(Object, u8) -> bool, list + 8, PARTS);
    if has_parts || read::<u32>(object, 0x14) != BUILT.0 {
        return false;
    }
    let (assembly, extra) = lock(&CHANCE).assemblies.pop_front().unwrap();
    from_inside!(0x1_4004_2fa0, fn(Object, Object) -> Object, list, extra);
    if has_calculated(&assembly) {
        // The game frees it with the list.
        // SAFETY: any size is allowed, and blocks of the game come from the C library here.
        let calculated = unsafe { libc::calloc(1, 0x28) }.expose_provenance();
        let calculated = from_inside!(0x1_400c_5bf0, fn(Object) -> Object, calculated);
        from_inside!(0x1_4004_2fa0, fn(Object, Object) -> Object, list, calculated);
    }
    true
}

/// Fills an array of the game with what comes from a list.
fn fill(list: Object, level: u16, count: u16, results: Object) {
    /// Where lists have what all of them share, and the size of a result.
    const LIST: usize = 0x68;
    const SIZE: u32 = 0x58;
    let drawn = {
        let mut chance = lock(&CHANCE);
        chance.asked.push((FormId(read(list - LIST, 0x14)), level, count));
        chance.drawn.pop_front().unwrap()
    };
    if read::<Object>(results, 8) == 0 && !drawn.is_empty() {
        from_inside!(0x1_41b1_12d0, fn(Object, u32, u32) -> bool, results, drawn.len() as u32, SIZE);
    }
    let items: Object = read(results, 8);
    for (place, Drawn { object, title, count, owned }) in drawn.iter().enumerate() {
        let item = items + place * SIZE as usize;
        for word in 0..SIZE as usize / 8 {
            write(item, word * 8, 0_u64);
        }
        write(item, 0, find_form(object.0));
        write(item, 8, title.map_or(0, name_of));
        write(item, 0x10, *count);
        write_owned(item + 0x18, owned);
    }
    write(results, 0x18, drawn.len() as u32);
}

/// Names end with a zero here.
const NAMES: [&str; 2] = ["Good\0", "\0"];

fn name_of(title: &str) -> Object {
    let name = NAMES.iter().find(|name| name.trim_end_matches('\0') == title).unwrap();
    name.as_ptr().expose_provenance()
}

/// Writes a `ContainerItemExtra`.
fn write_owned(place: Object, owned: &Owned) {
    write(place, 0, owned.owner.map_or(0, |owner| find_form(owner.id.0)));
    let is_person = owned.owner.is_some_and(|owner| owner.id == OWNERS[0]);
    let condition = if is_person { find_form(owned.condition) as u64 } else { owned.condition.into() };
    write(place, 8, condition);
    write(place, 0x10, owned.health);
}

/// Stands in for `TESLeveledList::CalculateCurrentFormList`.
extern "win64" fn draw(list: Object, level: u16, count: u16, results: Object) {
    fill(list, level, count, results);
}

/// Stands in for `TESLeveledList::CalculateCurrentFormListForRef`.
extern "win64" fn draw_for(list: Object, _reference: Object, results: Object) {
    fill(list, LEVEL, 1, results);
}

const LEVEL: u16 = 7;

extern "win64" fn level(_: Object) -> u16 {
    LEVEL
}

extern "win64" fn no() -> bool {
    false
}

extern "win64" fn moved(from: u32, to: u32, object: u32, count: u32, reference: u32, unique: u16) {
    let id = |id: u32| Some(FormId(id)).filter(|id| *id != FormId(0));
    lock(&TOLD).push(Event::Moved(Moved {
        object: FormId(object),
        count,
        from: id(from),
        to: id(to),
        reference: id(reference),
        unique: Some(unique).filter(|&unique| unique != 0),
    }));
}

extern "win64" fn renumbered(old: u16, old_container: u32, new: u16, new_container: u32, object: u32) {
    let unique = |number, container| (number != 0).then_some(UniqueNumber { number, container: FormId(container) });
    let (before, after) = (unique(old, old_container), unique(new, new_container));
    lock(&TOLD).push(Event::Renumbered { object: FormId(object), before, after });
}

extern "win64" fn sold(_player: Object, container: u32, number: u16) {
    lock(&TOLD).push(Event::Sold(UniqueNumber { number, container: FormId(container) }));
}

/// Stands in for `ActorEquipManager::UnequipObject`: takes the stack off and joins it with others.
extern "win64" fn take_off(_: Object, actor: Object, object: &Object, count: u32, _slot: Object, stack: u32) -> bool {
    const WORN_AND_FIXED: u16 = 0xf;
    lock(&TOLD).push(Event::TakenOff { holder: FormId(read(actor, 0x14)), object: FormId(read(*object, 0x14)), count });
    let item = super::item_there(read(actor, INVENTORY), FormId(read(*object, 0x14))).unwrap();
    let mut place: Object = read(item, 8);
    for _ in 0..stack {
        place = read(place, 0x10);
    }
    write(place, 0x24, read::<u16>(place, 0x24) & !WORN_AND_FIXED);
    from_inside!(0x1_401a_7ca0, fn(Object), item);
    true
}

/// Stands in for `TESObjectREFR::DropItemIntoWorld`.
extern "win64" fn put_into_world(
    _holder: Object,
    handle: &mut u32,
    object: Object,
    count: u32,
    _before: Object,
    _place: Object,
    _angle: Object,
    list: Object,
) -> Object {
    let lying = *lock(&LYING);
    lock(&DROPPED).push((FormId(read(object, 0x14)), count, extras_there(list)));
    write(list, 0, read::<u32>(list, 0) + 1);
    write(lying, 0x100, list);
    write(lying, 0xe0, object);
    from_inside!(0x1_4041_1410, fn(Object, &mut u32) -> Object, lying, handle);
    std::ptr::from_mut(handle).expose_provenance()
}

/// Where references have their inventory.
const INVENTORY: usize = 0xf8;

/// The game, which asks the stand-ins above.
fn alone() -> MutexGuard<'static, Game> {
    /// The game's own state, of which only flags are asked that are not set.
    static STATE: [u64; 0x200] = [0; 0x200];
    static IS_READY: OnceLock<()> = OnceLock::new();

    let mut game = game();
    let replacements: [(usize, *const c_void); 26] = [
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_4005_17b0, assemble as *const c_void),
        (0x1_4015_bdb0, draw as *const c_void),
        (0x1_4015_c590, draw_for as *const c_void),
        (0x1_4043_5500, moved as *const c_void),
        (0x1_4043_7f20, renumbered as *const c_void),
        (0x1_4043_74f0, sold as *const c_void),
        (0x1_40e1_c0b0, take_off as *const c_void),
        (0x1_403f_a580, put_into_world as *const c_void),
        // `TESObjectREFR::GetCalcLevel`, `TESActorBaseData::GetLevel`.
        (0x1_4047_f570, level as *const c_void),
        (0x1_4014_97f0, level as *const c_void),
        // `PowerArmor::QActorInPowerArmor`.
        (0x1_409c_c980, no as *const c_void),
        // `ExtraDataList::CreateInstanceData`, `HandleItemRemoval`, what notes changes, and what menus hear.
        (0x1_4008_a260, nothing as *const c_void),
        (0x1_401a_4050, nothing as *const c_void),
        (0x1_4015_2950, nothing as *const c_void),
        (0x1_4042_c5c0, nothing as *const c_void),
        (0x1_412b_9820, nothing as *const c_void),
        (0x1_401a_33e0, nothing as *const c_void),
        (0x1_40d6_0120, nothing as *const c_void),
        (0x1_401a_3530, nothing as *const c_void),
        (0x1_40ae_1250, nothing as *const c_void),
        (0x1_40ae_1380, nothing as *const c_void),
        (0x1_40ae_1280, nothing as *const c_void),
        // `TESObjectREFR::InitScripts`, `SetStartingWorldOrCellForRef`, `Actor::ClearProcessItems`.
        (0x1_403f_da00, nothing as *const c_void),
        (0x1_4009_6330, nothing as *const c_void),
        (0x1_40da_21b0, nothing as *const c_void),
    ];
    // SAFETY: the signatures are those of the originals, or nothing is read of them.
    unsafe {
        for (address, function) in replacements {
            game.replace(address, function);
        }
        *game.global::<usize>(0x1_45a7_3360) = STATE.as_ptr().expose_provenance();
        *game.global::<usize>(0x1_45aa_4278) = STATE.as_ptr().expose_provenance();
    }
    IS_READY.get_or_init(|| {
        call!(game, 0x1_40d4_d320, fn());
        for (tag, id, flags, version, data) in records() {
            // The game asks for forms while it reads one.
            let is_new = known().get(&id.0).is_none();
            if is_new {
                let form = game.load_form_with(tag, flags, version, &data).address;
                write(form, 0x14, id.0);
                known().insert(id.0, form);
            }
        }
        /// Where weapons have the list with ammunition for others than the player.
        const AMMO_LIST: usize = 0x1f8;
        write(find_form(BUILT.0), AMMO_LIST, find_form(LISTS[2].0));
        /// Where outfits have their pieces, which are numbers until here.
        const ITEMS: usize = 0x20;
        for (outfit, pieces) in OUTFITS.iter().zip(PIECES) {
            write(read(find_form(outfit.0), ITEMS), 0, pieces.map(|piece| find_form(piece.0)));
        }
    });
    *lock(&LYING) = make_reference(&game, FormId(0x0100_00ff), find_form(CHEST.0), false);
    *lock(&SLOT) = 0;
    lock(&TOLD).clear();
    lock(&DROPPED).clear();
    game
}

/// Makes a reference that the game can hold on to.
///
/// Somebody is one that says that it is an actor, and has room for what the game looks for there, as only functions
/// for all references are called.
pub fn make_reference(game: &Game, id: FormId, base: Object, is_actor: bool) -> Object {
    /// The type that the game sees in actors, and their size.
    const ACTOR: u8 = 0x41;
    const ACTOR_SIZE: usize = 0x490;
    /// Where the thread has whether new forms get no number.
    const HAS_NO_NUMBER: usize = 0x6fa;

    let place = Box::leak(vec![0_u128; ACTOR_SIZE / 16].into_boxed_slice()).as_mut_ptr().expose_provenance();
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    // SAFETY: the game has a flag there.
    let before = unsafe { has_no_number.replace(true) };
    call!(game, 0x1_403e_b590, fn(Object) -> Object, place);
    // SAFETY: as above.
    unsafe { has_no_number.write(before) };
    if is_actor {
        write(place, 0x1a, ACTOR);
    }
    write(place, 0x14, id.0);
    write(place, 0xe0, base);
    known().insert(id.0, place);
    place
}

/// What a form that holds things keeps them in.
fn container_of(game: &Game, form: Object) -> Object {
    call!(game, 0x1_4015_4b60, fn(Object, u32) -> Object, form, u32::from_be_bytes(*b"TNCC"))
}

/// Puts things into a form of the game, and gives them in the order that it has then.
fn set_contents(game: &Game, form: Object, contents: &[ContainedItem]) -> Contents {
    let container = container_of(game, form);
    write(container, 0x10, 0_u32);
    write(container, 8, 0_usize);
    for entry in contents {
        let owned = entry.ownership.map(|owned| {
            let place = Box::leak(Box::new([0_u64; 3])).as_mut_ptr().expose_provenance();
            write_owned(place, &owned);
            place
        });
        let object = find_form(entry.item.unwrap().id.0);
        call!(
            game,
            0x1_4014_e9d0,
            fn(Object, Object, i32, Object) -> Object,
            container,
            object,
            entry.count,
            owned.unwrap_or(0)
        );
    }
    let entries: Object = read(container, 8);
    let entry = |place: usize| {
        let entry: Object = read(entries, place * 8);
        let owned: Object = read(entry, 0x10);
        let owned = (owned != 0).then(|| {
            let owner: Object = read(owned, 0);
            let owner = (owner != 0).then(|| FormId(read(owner, 0x14)));
            let condition = match owner {
                Some(id) if id == OWNERS[0] => {
                    let global: Object = read(owned, 8);
                    if global == 0 { 0 } else { read(global, 0x14) }
                }
                _ => read(owned, 8),
            };
            Owned { owner: owner.map(Link::new), condition, health: read(owned, 0x10) }
        });
        ContainedItem {
            item: Some(Link::new(FormId(read(read(entry, 8), 0x14)))),
            count: read(entry, 0),
            ownership: owned,
        }
    };
    let mut result = Contents::default();
    result.items = (0..read::<u32>(container, 0x10) as usize).map(entry).collect();
    result
}

fn any_owned(random: &mut Random) -> Owned {
    let owner = [None, Some(OWNERS[0]), Some(OWNERS[1])][random.below(3) as usize];
    let condition = match owner {
        Some(id) if id == OWNERS[0] => [0, GLOBAL.0][random.below(2) as usize],
        Some(_) => [u32::MAX, 0, 3][random.below(3) as usize],
        None => 0,
    };
    Owned { owner: owner.map(Link::new), condition, health: [1.0, 1.0, 1.00005, 0.5, 1.7][random.below(5) as usize] }
}

/// Lets chance give both the same, and forgets what was asked before.
fn prepare(game: &Game, random: &mut Random) -> Ours {
    let assemblies: Vec<_> = (0..60)
        .map(|_| Assembly { template: Some(0), parts: (0..random.below(3)).map(|_| any_part(random)).collect() })
        .collect();
    let drawn = |random: &mut Random| {
        let one = |random: &mut Random| Drawn {
            // Weapons with parts bring ammunition, for which a list is asked again.
            object: THINGS[random.below(6) as usize],
            title: [None, Some("Good"), Some("")][random.below(3) as usize],
            count: 1 + random.below(3) as i32,
            owned: any_owned(random),
        };
        (0..random.below(3)).map(|_| one(random)).collect::<Vec<_>>()
    };
    // No weapons at the end, so that it does.
    let drawn: Vec<_> = (0..200).map(|place| if place < 6 { drawn(random) } else { Vec::new() }).collect();
    let extras = assemblies.iter().map(|assembly| {
        let list = make_particulars(game, &Particulars { assembly: Some(assembly.clone()), ..Particulars::default() });
        // The list is never used again.
        let mut extra: Object = read(list, 8);
        while read::<u8>(extra, 0x12) != PARTS {
            extra = read(extra, 8);
        }
        write(extra, 8, 0_usize);
        (assembly.clone(), extra)
    });
    *lock(&CHANCE) = Chance { assemblies: extras.collect(), drawn: drawn.clone().into(), asked: Vec::new() };
    Ours { assemblies: assemblies.into(), drawn: drawn.into(), asked: Vec::new() }
}

/// Somebody or something in both, and what it has.
struct Both {
    holder: Holder,
    ours: Inventory,
    theirs: Object,
}

const IDS: [FormId; 2] = [FormId(0x0100_0001), FormId(0x0100_0002)];

impl Both {
    /// An empty one.
    fn new(game: &Game, place: usize, is_actor: bool, owner: Option<FormId>) -> Self {
        let theirs = make_reference(game, IDS[place], find_form(CHEST.0), is_actor);
        set_contents(game, find_form(CHEST.0), &[]);
        if let Some(owner) = owner {
            call!(game, 0x1_4008_6740, fn(Object, Object, bool), read(theirs, 0x100), find_form(owner.0), false);
        }
        assert!(call!(game, 0x1_403f_c990, fn(Object) -> bool, theirs));
        let holder = Holder {
            id: IDS[place],
            base: CHEST,
            kind: if is_actor { HolderKind::Living } else { HolderKind::Container },
            owner: owner.map(|owner| Who::Base(Link::<Any>::new(owner))),
            level: LEVEL,
        };
        Self { holder, ours: Inventory::default(), theirs }
    }

    fn same(&self, context: &str) {
        assert_eq!(list_here(&self.ours), list_there(read(self.theirs, INVENTORY)), "{context}");
    }
}

/// `TESObjectREFR::RemoveItemData`.
#[repr(C)]
struct RemoveItemData {
    capacity: u32,
    unused: u32,
    stacks: [u32; 4],
    size: u32,
    object: Object,
    count: u32,
    reason: u32,
    other: Object,
    place: Object,
    angle: Object,
}

/// Lets somebody in the game give things away.
fn remove_there(game: &Game, holder: Object, removal: &Removal<'_>, reason: u32, other: Object) {
    const IS_HERE: u32 = 1 << 31;
    let mut stacks = [0; 4];
    for (stack, place) in stacks.iter_mut().zip(removal.stacks) {
        *stack = *place as u32;
    }
    let mut data = RemoveItemData {
        capacity: 4 | IS_HERE,
        unused: 0,
        stacks,
        size: removal.stacks.len() as u32,
        object: find_form(removal.object.0),
        count: removal.count,
        reason,
        other,
        place: 0,
        angle: 0,
    };
    let mut handle = 0;
    call!(game, 0x1_403f_9830, fn(Object, &mut u32, &mut RemoveItemData) -> Object, holder, &mut handle, &mut data);
}

/// Gives somebody in the game things.
fn add_there(game: &Game, holder: Object, delivery: &Delivery, from: Object, picked_up: Object) {
    let list = make_particulars(game, &delivery.particulars);
    // Whom it is given to holds on to it, and lets go of it.
    write(list, 0, 1_u32);
    let Delivery { object, count, .. } = delivery;
    call!(
        game,
        0x1_403f_bb00,
        fn(Object, Object, &Object, u32, Object, Object, Object),
        holder,
        find_form(object.0),
        &list,
        *count,
        from,
        0,
        picked_up
    );
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_move_the_same(seed: u32) {
        let (game, forms) = (alone(), forms());
        let random = &mut Random::new(seed);
        let chance = &mut prepare(&game, random);
        let mut events = Vec::new();
        let owner = |random: &mut Random| (random.below(2) == 0).then(|| OWNERS[random.below(2) as usize]);
        let mut both = [0, 1].map(|place| Both::new(&game, place, random.below(2) == 0, owner(random)));
        for deed in 0..25 {
            let exchange = &mut Exchange { forms, supply: chance, events: &mut events };
            let from = random.below(2) as usize;
            let (left, right) = both.split_at_mut(1);
            let (somebody, other) = if from == 0 { (&mut left[0], &mut right[0]) } else { (&mut right[0], &mut left[0]) };
            let object = THINGS[random.below(7) as usize];
            let stacks = somebody.ours.get(object).map_or(0, |held| held.stacks().len() as u32);
            let action = random.below(10);
            let mut count = 1 + random.below(6);
            match action {
                0..=3 => {
                    let mut particulars = if random.below(2) == 0 { Particulars::default() } else { any_thing(random) };
                    if object == BUILT && random.below(2) == 0 {
                        particulars.assembly = None;
                    }
                    if object != BUILT && object != SINGLE && random.below(10) == 0 {
                        count = 70_000;
                    }
                    let mut delivery = Delivery { particulars, ..Delivery::new(object, count) };
                    let picked_up = if random.below(4) == 0 {
                        let flags = if random.below(2) == 0 { IS_UNIQUE } else { 0 };
                        let lying = *lock(&LYING);
                        write(lying, 0x10, flags);
                        delivery.picked_up = Some((FormId(read(lying, 0x14)), flags));
                        lying
                    } else {
                        0
                    };
                    let before = if random.below(2) == 0 { other.theirs } else { 0 };
                    delivery.from = (before != 0).then_some(other.holder.id);
                    add_there(&game, somebody.theirs, &delivery, before, picked_up);
                    somebody.ours.receive(&somebody.holder, delivery, exchange);
                }
                4 if stacks > 0 => {
                    // Somebody wears something.
                    let place = random.below(stacks) as usize;
                    let held = somebody.ours.get(object).unwrap();
                    let like = held.stacks()[place].particulars.clone();
                    let item = super::item_there(read(somebody.theirs, INVENTORY), object).unwrap();
                    let list = make_particulars(&game, &like);
                    call!(game, 0x1_401a_6fd0, fn(Object, bool, Object, Object, u32, bool, bool),
                        item, true, list, 0, u32::MAX, false, false);
                    let wearing = Wearing {
                        like: Some(&like),
                        slot: Marks::FIRST_SLOT,
                        is_fixed: false,
                        is_forced: false,
                    };
                    somebody.ours.put_on(object, u32::MAX, wearing, forms);
                }
                9 => {
                    call!(game, 0x1_403f_e600, fn(Object), somebody.theirs);
                    somebody.ours.take_all_off(forms);
                }
                _ => {
                    // All different, as menus give them.
                    let mut places: Vec<usize> = (0..stacks as usize).collect();
                    places.truncate(random.below(4) as usize);
                    if random.below(2) == 0 {
                        places.reverse();
                    }
                    let removal = Removal { object, count, stacks: &places };
                    let (holder, other_there) = (somebody.holder, other.theirs);
                    match action {
                        // Otherwise the game does what `the_game_makes_favorites_of_others` shows.
                        5 | 6 if other.ours.get(object).is_none_or(|held| held.favorite_key().is_none()) => {
                            let (reason, number) =
                                [(Reason::Ordinary, 4), (Reason::Stealing, 1), (Reason::Selling, 2)][random.below(3) as usize];
                            remove_there(&game, somebody.theirs, &removal, number, other_there);
                            let to = (&other.holder, &mut other.ours);
                            somebody.ours.hand_over(&holder, removal, reason, to, exchange);
                        }
                        5..=7 => {
                            remove_there(&game, somebody.theirs, &removal, 0, 0);
                            somebody.ours.discard(&holder, removal, exchange);
                        }
                        _ => {
                            const DROPPING: u32 = 3;
                            lock(&DROPPED).clear();
                            remove_there(&game, somebody.theirs, &removal, DROPPING, 0);
                            let mut dropped = somebody.ours.drop(&holder, removal, exchange);
                            let theirs = lock(&DROPPED).clone();
                            let ours: Vec<_> = dropped.iter()
                                .map(|dropped| (dropped.object, dropped.count, extras_here(&dropped.particulars)))
                                .collect();
                            assert_eq!(ours, theirs, "{deed}");
                            let reference = FormId(read(*lock(&LYING), 0x14));
                            for dropped in &mut dropped {
                                dropped.announce(holder.id, reference, exchange.events);
                            }
                        }
                    }
                }
            }
            let context = format!("deed {deed}: {action} with {object}");
            for both in &both {
                both.same(&context);
            }
            // Ours are only in the world after all are dropped.
            if action == 8 {
                let is_later = |event: &Event| !matches!(event, Event::TakenOff { .. });
                events.sort_by_key(is_later);
                lock(&TOLD).sort_by_key(is_later);
            }
            assert_eq!(events, *lock(&TOLD), "{context}");
            events.clear();
            lock(&TOLD).clear();
        }
        assert_eq!(chance.asked, lock(&CHANCE).asked);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn containers_are_filled_the_same(seed: u32) {
        let (game, forms) = (alone(), forms());
        let random = &mut Random::new(seed);
        let chance = &mut prepare(&game, random);
        let first: Vec<_> = chance.drawn.iter().take(6).cloned().collect();
        let mut events = Vec::new();
        let is_person = random.below(3) == 0;
        let base = if is_person { SOMEBODY } else { CHEST };
        let entry = |random: &mut Random| {
            let objects = [WHOLE, LABELED, BUILT, ARMOR, AMMO, SINGLE, CAPS, LISTS[0], LISTS[1], WHOLE];
            let item = objects[random.below(objects.len() as u32) as usize];
            // More than one of a list with health is the mistake of the original that the next test shows.
            ContainedItem {
                item: Some(Link::new(item)),
                count: 1 + random.below(3) as i32,
                ownership: (random.below(2) == 0 && !LISTS.contains(&item)).then(|| any_owned(random)),
            }
        };
        let contents: Vec<_> = (0..random.below(6)).map(|_| entry(random)).collect();
        let mut contents = set_contents(&game, find_form(base.0), &contents);
        if random.below(3) == 0 && let Some(entry) = contents.items.first_mut() {
            // Only a mod can have none of something.
            entry.count = 0;
            write(read(read(container_of(&game, find_form(base.0)), 8), 0), 0, 0_i32);
        }
        let theirs = make_reference(&game, IDS[0], find_form(base.0), is_person);
        let mut person = Person::default();
        let holder = Holder {
            id: IDS[0],
            base,
            kind: if is_person { HolderKind::Living } else { HolderKind::Container },
            owner: None,
            level: LEVEL,
        };
        if is_person {
            /// Where people have their outfit, and behind it that for the night.
            const OUTFITS_OF_PERSON: usize = 0x2b0;
            person.contents = contents.clone();
            let [by_day, by_night] = OUTFITS.map(|outfit| (random.below(3) > 0).then(|| Link::<Any>::new(outfit)));
            (person.outfit, person.sleep_outfit) = (by_day, by_night);
            let there = [by_day, by_night].map(|outfit| outfit.map_or(0, |outfit| find_form(outfit.id.0)));
            write(find_form(SOMEBODY.0), OUTFITS_OF_PERSON, there);
        }
        let source = Source { contents: &contents, person: is_person.then_some(&person), lists_of_parts: &[] };
        let exchange = &mut Exchange { forms, supply: chance, events: &mut events };
        let is_filled = call!(game, 0x1_403f_d7c0, fn(Object, bool) -> bool, theirs, false);
        if !is_person {
            assert_eq!(is_filled_at_once(&contents, forms), is_filled, "{contents:?}");
        } else if !is_filled {
            // Only somebody in a cell that is loaded is filled without a reason, and that is not here.
            return Ok(());
        }
        // Others are filled as soon as something changes.
        assert!(call!(game, 0x1_403f_c990, fn(Object) -> bool, theirs));
        let ours = Inventory::first_look(&holder, source, exchange);
        let mut both = Both { holder, ours, theirs };
        both.same("first look");
        assert_eq!(*exchange.events, *lock(&TOLD));

        for time in 0..3 {
            let extra = any_thing(random);
            let delivery = Delivery { particulars: extra, ..Delivery::new(WHOLE, 2) };
            add_there(&game, theirs, &delivery, 0, 0);
            both.ours.receive(&holder, delivery, exchange);
            let is_only_leveled = random.below(2) == 0;
            call!(game, 0x1_4040_e690, fn(Object, bool), theirs, is_only_leveled);
            assert!(call!(game, 0x1_403f_c990, fn(Object) -> bool, theirs));
            both.ours.refill(&holder, source, is_only_leveled, 0, exchange);
            both.same(&format!("refill {time} {is_only_leveled}"));
            assert_eq!(*exchange.events, *lock(&TOLD));
        }
        assert_eq!(chance.asked, lock(&CHANCE).asked, "{contents:?} {:?} {:?}", list_here(&both.ours), first);
    }
}

/// Particulars with an owner that the forms here have.
fn any_thing(random: &mut Random) -> Particulars {
    let mut particulars = any_particulars(random);
    // The forms of the other tests.
    particulars.ownership.owner = (random.below(3) == 0).then(|| Owner {
        who: Who::Base(Link::<Any>::new(OWNERS[random.below(2) as usize])),
        is_no_crime: random.below(2) == 0,
    });
    particulars
}

/// Somebody takes something from a chest that looks like a favorite of theirs. In the game, what is still in the chest
/// becomes a favorite too, as it shares its extra data while it moves. Nobody sees that, and ours does not do it.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_makes_favorites_of_others() {
    let (game, forms) = (alone(), forms());
    let random = &mut Random::new(1);
    let chance = &mut prepare(&game, random);
    let mut chest = Both::new(&game, 0, false, None);
    let mut somebody = Both::new(&game, 1, true, None);
    let exchange = &mut Exchange { forms, supply: chance, events: &mut Vec::new() };
    let thing = |key: Option<i8>, time_left: Option<f32>| {
        let mut delivery = Delivery::new(WHOLE, 1);
        (delivery.particulars.item.favorite_key, delivery.particulars.item.time_left) = (key, time_left);
        delivery
    };
    // Different, but not in menus.
    let mut give = |both: &mut Both, delivery: Delivery| {
        add_there(&game, both.theirs, &delivery, 0, 0);
        both.ours.receive(&both.holder, delivery, exchange);
    };
    give(&mut chest, thing(None, None));
    give(&mut chest, thing(None, Some(1.0)));
    give(&mut somebody, thing(Some(3), Some(2.0)));
    let removal = Removal { object: WHOLE, count: 1, stacks: &[0] };
    remove_there(&game, chest.theirs, &removal, 4, somebody.theirs);
    let to = (&somebody.holder, &mut somebody.ours);
    chest.ours.hand_over(&chest.holder, removal, Reason::Ordinary, to, exchange);
    somebody.same("what somebody has");
    const FAVORITE: u8 = 0x49;
    let is_favorite = |list: &Listed| list[0].1[0].2.contains_key(&FAVORITE);
    assert!(is_favorite(&list_there(read(chest.theirs, INVENTORY))));
    assert!(!is_favorite(&list_here(&chest.ours)));
}

/// Somebody gives a whole stack away that is worn, and then one that is not. As another stack looks like the first, that
/// one is worn now, and the game takes the second one off instead. That is so if scripts and menus name several stacks.
#[test]
#[ignore = "needs the game's executable"]
fn the_wrong_stack_is_taken_off_in_both() {
    let (game, forms) = (alone(), forms());
    let chance = &mut prepare(&game, &mut Random::new(1));
    let mut somebody = Both::new(&game, 0, true, None);
    let exchange = &mut Exchange { forms, supply: chance, events: &mut Vec::new() };
    for (time_left, charge) in [(None, None), (Some(1.0), None), (None, Some(1.0))] {
        let mut delivery = Delivery::new(WHOLE, 1);
        (delivery.particulars.item.time_left, delivery.particulars.item.charge) = (time_left, charge);
        add_there(&game, somebody.theirs, &delivery, 0, 0);
        somebody.ours.receive(&somebody.holder, delivery, exchange);
    }
    let item = super::item_there(read(somebody.theirs, INVENTORY), WHOLE).unwrap();
    call!(
        game,
        0x1_401a_6fd0,
        fn(Object, bool, Object, Object, u32, bool, bool),
        item,
        true,
        0,
        0,
        u32::MAX,
        false,
        false
    );
    let wearing = Wearing { like: None, slot: Marks::FIRST_SLOT, is_fixed: false, is_forced: false };
    somebody.ours.put_on(WHOLE, u32::MAX, wearing, forms);
    lock(&TOLD).clear();
    exchange.events.clear();

    let removal = Removal { object: WHOLE, count: 2, stacks: &[0, 2] };
    remove_there(&game, somebody.theirs, &removal, 0, 0);
    somebody.ours.discard(&somebody.holder, removal, exchange);
    somebody.same("after two stacks are gone");
    assert_eq!(*exchange.events, *lock(&TOLD));
    assert!(matches!(exchange.events[..], [Event::Moved(_), Event::TakenOff { .. }, Event::Moved(_)]));
}
