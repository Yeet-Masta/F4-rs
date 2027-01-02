//! A small made-up world with a thing of each kind, which the game's own rules for handles look at.
//!
//! What a handle means is the game's `GameScript::HandlePolicy`. Made up are only the things that it looks up: forms of
//! which the kind, the number and a few pointers count.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_script::{Carried, Handle, NoScript, Surroundings};

use super::original::{Files, Original, get, make_text};

/// Kinds of forms in the original.
const REFERENCE: u8 = 0x40;
const ACTOR: u8 = 0x41;
const QUEST: u8 = 0x50;
/// The kind of the last form. Those of aliases, effects and layers come behind it.
const FORMS: u32 = 0xa0;

/// Somebody who carries things.
pub const OWNER: FormId = FormId(0x0100_0041);
/// A reference that [`OWNER`] carries.
pub const TAKEN: Carried = Carried { owner: OWNER, item: 1 };
/// An item that never was a reference.
pub const PLAIN: Carried = Carried { owner: OWNER, item: 2 };
pub const TAKEN_REFERENCE: FormId = FormId(0x0100_0800);
const GONE: FormId = FormId(0x0100_0999);
pub const THE_QUEST: FormId = FormId(0x0100_0050);

#[derive(Clone, Copy, Debug, PartialEq)]
enum AliasKind {
    Reference,
    Location,
    Collection,
}

/// What is in the world, with the places of what stands for it in the original.
#[derive(Default)]
struct Made {
    things: HashMap<u64, usize>,
    aliases: HashMap<usize, AliasKind>,
}

thread_local! {
    static MADE: RefCell<Made> = RefCell::default();
}

fn place_of(handle: Handle) -> Option<usize> {
    MADE.with_borrow(|made| made.things.get(&handle.bits()).copied())
}

/// What stands at a place. A reference that is carried is found as the reference.
pub fn handle_at(place: usize) -> Option<Handle> {
    MADE.with_borrow(|made| {
        let found = made.things.iter().find(|&(_, &other)| other == place)?;
        Handle::from_bits(*found.0)
    })
}

extern "win64" fn form(number: u32) -> usize {
    place_of(Handle::Form(FormId(number))).unwrap_or(0)
}

/// The original gives a byte, but whoever asks compares all of the register.
extern "win64" fn kind_of_form(number: u32) -> u32 {
    place_of(Handle::Form(FormId(number))).map_or(0, |place| u32::from(get::<u8>(place, 0x1a)))
}

extern "win64" fn alias(number: u16, quest: u32) -> usize {
    place_of(Handle::Alias { quest: FormId(quest), alias: number }).unwrap_or(0)
}

extern "win64" fn alias_of_quest(quest: usize, number: u32) -> usize {
    alias(number as u16, get(quest, 0x14))
}

fn alias_if(place: usize, kind: AliasKind) -> usize {
    if MADE.with_borrow(|made| made.aliases.get(&place) == Some(&kind)) { place } else { 0 }
}

extern "win64" fn as_location_alias(place: usize) -> usize {
    alias_if(place, AliasKind::Location)
}

extern "win64" fn as_reference_alias(place: usize) -> usize {
    alias_if(place, AliasKind::Reference)
}

extern "win64" fn as_collection_alias(place: usize) -> usize {
    alias_if(place, AliasKind::Collection)
}

extern "win64" fn reference_of_item(item: u16, owner: u32) -> usize {
    original_of(Carried { owner: FormId(owner), item }).map_or(0, |reference| form(reference.0))
}

fn original_of(item: Carried) -> Option<FormId> {
    (item == TAKEN).then_some(TAKEN_REFERENCE)
}

fn item_of(reference: u32) -> Option<Carried> {
    (FormId(reference) == TAKEN_REFERENCE).then_some(TAKEN)
}

/// Stands in for `ExtraDataList::GetContainerReferenceHandle`. Each reference stands for its own list, and the number of
/// whoever carries it for the handle.
unsafe extern "win64" fn owner_of(reference: usize, owner: *mut u32) -> *mut u32 {
    let item = item_of(get(reference, 0x14));
    // SAFETY: the game has room for a handle there.
    unsafe { *owner = item.map_or(0, |item| item.owner.0) };
    owner
}

/// Stands in for `BSPointerHandleManagerInterface::GetSmartPointer`.
unsafe extern "win64" fn resolve(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: the game passes the handle that it got above, and room for a pointer.
    unsafe {
        *found = form(*handle);
        *found != 0
    }
}

/// Stands in for `TESObjectREFR::GetInventoryItem`.
extern "win64" fn entry(owner: usize, _: usize) -> usize {
    owner
}

/// Stands in for the walk through the stacks of an item that looks for the number of a reference.
unsafe extern "win64" fn find_number(_: usize, visitor: *mut usize) {
    // SAFETY: the visitor begins with the reference, and has the number after a result of 4 bytes.
    unsafe {
        let item = item_of(get(*visitor, 0x14));
        *visitor.byte_add(0xc).cast::<u16>() = item.map_or(0, |item| item.item);
    }
}

/// Stands in for the walk through the effects on somebody.
unsafe extern "win64" fn find_effect(list: usize, wanted: *mut usize) {
    // SAFETY: what looks for an effect has its number, and then room for a pointer.
    unsafe {
        let effect = *wanted.cast::<u16>();
        let target = FormId(get(list, 0x14));
        *wanted.add(1) = place_of(Handle::Effect { target, effect }).unwrap_or(0);
    }
}

extern "win64" fn has_layer(_: usize, layer: u32) -> bool {
    place_of(Handle::InputLayer(layer)).is_some()
}

unsafe extern "win64" fn layer(_: usize, layer: u32, found: *mut usize) -> bool {
    let place = place_of(Handle::InputLayer(layer));
    // SAFETY: the game has room for a pointer there.
    unsafe { *found = place.unwrap_or(0) };
    place.is_some()
}

extern "win64" fn itself(this: usize) -> usize {
    this
}

extern "win64" fn nothing() -> usize {
    0
}

/// The effects on somebody: the list stands at the actor.
extern "win64" fn effects(target: usize) -> usize {
    target - MAGIC_TARGET
}

/// Where an actor has its base class `MagicTarget`.
const MAGIC_TARGET: usize = 0x110;
/// How often the made-up things are in use: they never go away.
const IN_USE: u32 = 1 << 20;

/// Memory with zeros that stays until the process ends.
pub fn memory(words: usize) -> *mut usize {
    Box::leak(vec![0_usize; words].into_boxed_slice()).as_mut_ptr()
}

/// A table of virtual functions of which only some do anything.
fn table(named: &[(usize, *const c_void)]) -> usize {
    let table = memory(64);
    for place in 0..64 {
        let function = named.iter().find(|&&(named, _)| named == place).map_or(nothing as *const c_void, |&(_, f)| f);
        // SAFETY: it has 64 places.
        unsafe { *table.add(place) = function.expose_provenance() };
    }
    table.expose_provenance()
}

/// # Safety
///
/// As for [`ptr::write_unaligned`](std::ptr::write_unaligned) with a `T`.
unsafe fn put<T>(place: *mut usize, value: T) {
    // SAFETY: the caller promises it.
    unsafe { place.cast::<T>().write_unaligned(value) };
}

/// Writes fields of an object that was made here.
macro_rules! write {
    ($object:expr, $($offset:expr => $value:expr),* $(,)?) => {
        // SAFETY: all objects are larger than these places.
        unsafe { $(put($object.byte_add($offset), $value);)* }
    };
}

fn make_form(number: FormId, kind: u8) -> usize {
    /// `TESForm::AsReference`, constant and not.
    const AS_REFERENCE: [usize; 2] = [0x190 / 8, 0x198 / 8];
    let is_reference = (REFERENCE..REFERENCE + 10).contains(&kind);
    let as_reference = AS_REFERENCE.map(|place| (place, itself as *const c_void));
    let functions = table(if is_reference { &as_reference } else { &[] });
    let form = memory(64);
    let place = form.expose_provenance();
    write!(form,
        0x0 => functions, 0x14 => number.0, 0x1a => kind, 0x20 => functions, 0x28 => IN_USE,
        0xe0 => place, 0x100 => place, MAGIC_TARGET => table(&[(7, effects as _)]),
    );
    place
}

/// `HandlePolicy::HandleIsType`.
type IsKind = unsafe extern "win64" fn(usize, u32, u64) -> bool;

/// The world, as the port asks about it. For the kinds of things it asks the game's own rules.
pub struct World {
    files: Files,
    /// The numbers of the classes of the game, by name in small letters.
    kinds: HashMap<Name, u32>,
    is_kind: IsKind,
    policy: usize,
    /// What the example of a class works on.
    pub collection: Vec<FormId>,
    /// What the next function gives.
    pub given: Vec<Option<Handle>>,
}

/// Where the game has its rules for handles.
const POLICY: usize = 0x1_4671_e578;

impl World {
    /// Puts the things into the game, and lets the machine look at handles as the game does.
    pub fn new(original: &Original<'_>, files: Files, classes: impl IntoIterator<Item = Name>) -> Self {
        /// `GameScript::HandlePolicy`'s table, and those of its functions that only ask.
        const RULES: usize = 0x1_42d9_24a8;
        const ASKING: [usize; 5] = [1, 2, 3, 7, 12];
        const IS_KIND: usize = 1;
        // The game remembers its rules when it makes the first object.
        original.object("ObjectReference").expect("the game has this class");
        let policy: usize = get(POLICY, 0);
        let functions = get::<*mut usize>(policy, 0);
        for place in ASKING {
            // SAFETY: the machine was made with a table of 24 functions, which was leaked and belongs to nobody else.
            unsafe { *functions.add(place) = get(RULES, place * 8) };
        }

        /// `IVirtualMachine::GetTypeIDForScriptObject`.
        const KIND_OF_CLASS: usize = 0x60;
        let machine = original.machine;
        // SAFETY: the signature of that function.
        let kind_of_class: unsafe extern "win64" fn(usize, *const usize, *mut u32) -> bool =
            unsafe { std::mem::transmute(get::<usize>(get(machine, 0), KIND_OF_CLASS)) };
        let mut kinds = HashMap::new();
        for class in classes {
            let (name, mut kind) = (make_text(&class.to_string()), 0);
            // SAFETY: as above.
            if unsafe { kind_of_class(machine, &raw const name, &raw mut kind) } {
                kinds.insert(class, kind);
            }
        }

        let mut made = Made::default();
        for kind in 1..FORMS {
            let number = FormId(0x0100_0000 + kind);
            made.things.insert(Handle::Form(number).bits(), make_form(number, kind as u8));
        }
        made.things.insert(Handle::Form(TAKEN_REFERENCE).bits(), make_form(TAKEN_REFERENCE, REFERENCE));
        let quest = made.things[&Handle::Form(THE_QUEST).bits()];
        for (number, kind) in [AliasKind::Reference, AliasKind::Location, AliasKind::Collection].into_iter().enumerate()
        {
            let alias = memory(8);
            write!(alias, 0x0 => table(&[]), 0x10 => quest, 0x18 => number as u32);
            let place = alias.expose_provenance();
            made.things.insert(Handle::Alias { quest: THE_QUEST, alias: number as u16 }.bits(), place);
            made.aliases.insert(place, kind);
        }
        let effect = memory(64);
        write!(effect, 0x0 => table(&[]), 0x8 => IN_USE, 0x8c => 3_u16);
        made.things.insert(Handle::Effect { target: OWNER, effect: 3 }.bits(), effect.expose_provenance());
        let layer = memory(1);
        write!(layer, 0x0 => 5_u32, 0x4 => IN_USE);
        made.things.insert(Handle::InputLayer(5).bits(), layer.expose_provenance());
        MADE.set(made);

        // SAFETY: the signature of that function.
        let is_kind = unsafe { std::mem::transmute::<usize, IsKind>(get(RULES, IS_KIND * 8)) };
        Self { files, kinds, is_kind, policy, collection: Vec::new(), given: Vec::new() }
    }

    /// Lets the game find the things. This is for all tests of this program.
    pub fn replace_lookups(game: &mut Game) {
        const LOOKUPS: [(usize, *const c_void); 16] = [
            (0x1_4015_2c90, form as _),
            (0x1_4015_2c60, kind_of_form as _),
            (0x1_412e_4b20, alias as _),
            (0x1_405d_98e0, alias_of_quest as _),
            (0x1_405f_4950, as_location_alias as _),
            (0x1_402a_c990, as_collection_alias as _),
            (0x1_4057_6c80, as_reference_alias as _),
            (0x1_412e_4cf0, reference_of_item as _),
            (0x1_4008_b660, owner_of as _),
            (0x1_4000_ac90, resolve as _),
            (0x1_403f_df70, entry as _),
            (0x1_412e_6140, find_number as _),
            (0x1_412e_5b40, find_effect as _),
            (0x1_41b2_0ae0, has_layer as _),
            (0x1_41b2_0b70, layer as _),
            (0x1_4015_3c60, nothing as _),
        ];
        for (address, function) in LOOKUPS {
            // SAFETY: each has the signature of what it stands in for.
            unsafe { game.replace(address, function) };
        }
        /// `GameVM`'s only instance, and where it has the rules.
        const GAME_MACHINE: usize = 0x1_458d_3308;
        const RULES_IN_MACHINE: usize = 0x1e0;
        let machine = memory(0x100);
        write!(machine, RULES_IN_MACHINE => 0x1_42d9_24a8_usize);
        // SAFETY: a pointer of the game's, which nothing else in this program uses.
        unsafe { *game.global(GAME_MACHINE) = machine };
    }

    /// Handles of each kind: of things that are there, that are gone, and that never were.
    pub fn handles(&self) -> Vec<Handle> {
        let forms = (1..FORMS).map(|kind| Handle::Form(FormId(0x0100_0000 + kind)));
        let alias = |quest, alias| Handle::Alias { quest, alias };
        let item = |owner, item| Handle::Item { owner, item };
        let effect = |target, effect| Handle::Effect { target, effect };
        let others = [
            Handle::Form(GONE),
            Handle::Form(TAKEN_REFERENCE),
            TAKEN.handle(),
            PLAIN.handle(),
            item(GONE, 1),
            item(THE_QUEST, 1),
            item(OWNER, u16::MAX),
            alias(THE_QUEST, 0),
            alias(THE_QUEST, 1),
            alias(THE_QUEST, 2),
            alias(THE_QUEST, 7),
            alias(OWNER, 0),
            alias(GONE, 0),
            effect(OWNER, 3),
            effect(OWNER, 4),
            effect(GONE, 3),
            effect(THE_QUEST, 3),
            Handle::InputLayer(5),
            Handle::InputLayer(6),
        ];
        forms.chain(others).collect()
    }

    /// Where the original has a thing.
    pub fn place(&self, handle: Handle) -> Option<usize> {
        place_of(handle)
    }
}

impl Surroundings for World {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        let data = self.files.get(&class.to_lowercase()).ok_or(NoScript::Missing)?;
        Ok(Script::read(data).unwrap())
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        format!("{handle:?}")
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        let &kind = self.kinds.get(&class)?;
        // SAFETY: the signature of that function, and the object that it belongs to.
        Some(unsafe { (self.is_kind)(self.policy, kind, handle.bits()) })
    }

    fn is_there(&self, handle: Handle) -> bool {
        place_of(handle).is_some()
    }

    fn reference_of(&self, item: Carried) -> Option<FormId> {
        original_of(item)
    }

    fn item_of(&self, reference: FormId) -> Option<Carried> {
        item_of(reference.0)
    }
}

const _: () = assert!(ACTOR as u32 + 0x0100_0000 == OWNER.0 && QUEST as u32 + 0x0100_0000 == THE_QUEST.0);
