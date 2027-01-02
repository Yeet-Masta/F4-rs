//! Weapons, shields, lights and magic of the owner's plugins and some made-up ones, as the port and the game have them.

use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs,
    sync::OnceLock,
};

use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    combat::EquipSlot,
    equipment::{Ammo, Armor, Weapon},
    explosion::Explosion,
    keyword::Keyword,
    light::Light,
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::{Enchantment, Ingestible, Spell},
    projectile::Projectile,
};
use f4_oracle::{data, game::Game, records::GameForm};

/// The types of records that matter here.
const READ: [Tag; 8] =
    [Keyword::TAG, EquipSlot::TAG, Explosion::TAG, Projectile::TAG, Ammo::TAG, Weapon::TAG, Armor::TAG, Light::TAG];

/// How many effects each magic has here.
pub const EFFECTS: usize = 3;
/// How many made-up ones there are of each kind of magic.
const MAGIC: u32 = 24;

struct Raw {
    tag: Tag,
    id: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// All forms on both sides.
pub struct Loaded {
    pub forms: Forms,
    addresses: HashMap<u32, usize>,
    ids: HashMap<usize, FormId>,
}

// SAFETY: the forms of the game are never freed, and only who has the game uses them.
unsafe impl Send for Loaded {}
// SAFETY: as above.
unsafe impl Sync for Loaded {}

static LOADED: OnceLock<Loaded> = OnceLock::new();

thread_local! {
    /// The plugin of the record that the game reads or links.
    static PLUGIN: Cell<Option<&'static Plugin>> = const { Cell::new(None) };
    /// What the game finds while it reads and links.
    static FOUND: Cell<Option<&'static HashMap<u32, usize>>> = const { Cell::new(None) };
}

/// Where forms have their number.
const NUMBER: usize = 0x14;

/// Finds a form of the game by its number.
pub extern "win64" fn form_of_number(number: u32) -> usize {
    match LOADED.get() {
        Some(loaded) => loaded.addresses.get(&number).copied().unwrap_or(0),
        None => FOUND.get().and_then(|found| found.get(&number).copied()).unwrap_or(0),
    }
}

/// All forms. The first time takes some seconds.
pub fn loaded(game: &mut Game) -> &'static Loaded {
    extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
        const BUILT_IN: u32 = 0x7ff;
        if let Some(plugin) = PLUGIN.get().filter(|_| *number > BUILT_IN) {
            *number = plugin.form_id(*number).0;
        }
    }

    if LOADED.get().is_none() {
        // `TESForm::GetFormByNumericID` and `AddCompileIndex`.
        let functions =
            [(0x1_4015_2c90, form_of_number as *const c_void), (0x1_4015_49f0, to_running_number as *const c_void)];
        let pointer = std::ptr::from_ref(game);
        // SAFETY: the signatures are those of the originals, and nothing else changes the game meanwhile.
        let loaded = unsafe { super::stage::replaced(game, &functions, || Loaded::new(&*pointer)) };
        LOADED.set(loaded).ok().expect("only who has the game does this");
    }
    LOADED.get().unwrap()
}

impl Loaded {
    fn new(game: &Game) -> Self {
        let (plugins, records) = records();
        let plugins: &'static [Plugin] = Box::leak(plugins.into_boxed_slice());
        let mut forms = Forms::default();
        // The last record of each form counts.
        let mut last: BTreeMap<FormId, (&'static Plugin, &Raw)> = BTreeMap::new();
        for (plugin, records) in plugins.iter().zip(&records) {
            forms.load(plugin, &contents(records), None).unwrap();
            last.extend(records.iter().map(|record| (plugin.form_id(record.id), (plugin, record))));
        }
        let mut addresses = HashMap::new();
        // Labels have to be there when something with labels is read.
        let (labels, others): (Vec<_>, Vec<_>) = last.iter().partition(|(_, (_, record))| record.tag == Keyword::TAG);
        let count = labels.len();
        for (place, (id, (plugin, record))) in labels.into_iter().chain(others).enumerate() {
            /// The flag of a form of no plugin.
            const IS_TEMPORARY: u32 = 0x4000;
            const FLAGS: usize = 0x10;

            if place == count {
                FOUND.set(Some(Box::leak(Box::new(addresses.clone()))));
            }
            PLUGIN.set(Some(plugin));
            let form = game.load_form_with(record.tag, record.flags, record.version, &record.data);
            // SAFETY: all forms have their number and their flags there.
            unsafe {
                ((form.address + NUMBER) as *mut u32).write(id.0);
                *((form.address + FLAGS) as *mut u32) &= !IS_TEMPORARY;
            }
            addresses.insert(id.0, form.address);
        }
        let addresses: &'static HashMap<u32, usize> = Box::leak(Box::new(addresses));
        FOUND.set(Some(addresses));
        for (id, (plugin, record)) in &last {
            const LINK_FORM: usize = 0x1_4015_2bc0;
            // The rest of magic is made up below.
            if [Spell::TAG, Enchantment::TAG, Ingestible::TAG].contains(&record.tag) {
                continue;
            }
            PLUGIN.set(Some(plugin));
            // SAFETY: the signature is that of `TESForm::InitItem`.
            unsafe {
                let link = game.function::<unsafe extern "win64" fn(usize)>(LINK_FORM);
                game.with_actor_values(|| link(addresses[&id.0]));
            }
        }
        PLUGIN.set(None);
        let ids = addresses.iter().map(|(&id, &address)| (address, FormId(id))).collect();
        let this = Self { forms, addresses: addresses.clone(), ids };
        this.finish_magic();
        this
    }

    /// Gives magic its slots and effects, which are only as real as somebody looks at them here.
    fn finish_magic(&self) {
        /// Where magic has its effects, and the one that counts for its projectile.
        const EFFECTS_OF_MAGIC: usize = 0x98;
        const MAIN_EFFECT: usize = 0xb8;
        /// Where spells and potions have their slot.
        const SLOT: usize = 0xd8;
        const SLOT_OF_POTION: usize = 0x150;
        /// Where an effect has its setting, and that the kind of its magic and the projectile.
        const SETTING: usize = 0x10;
        const ARCHETYPE: usize = 0xd0;
        const PROJECTILE: usize = 0xe0;
        const REANIMATES: u32 = 0x2f;

        let projectiles: Vec<_> = self.forms.projectiles.iter().map(|form| self.address(form.id)).collect();
        let spells = self.forms.spells.iter().map(|form| (form.id, SLOT, form.data.slot));
        let potions = self.forms.ingestibles.iter().map(|form| (form.id, SLOT_OF_POTION, form.data.slot));
        let others = self.forms.enchantments.iter().map(|form| (form.id, SLOT, None));
        for (id, place, slot) in spells.chain(potions).chain(others) {
            let mut effects = Vec::new();
            for place in 0..EFFECTS {
                let mut setting = super::stage::Object::new(0x200);
                let mut effect = super::stage::Object::new(0x30);
                setting.set(ARCHETYPE, if place == EFFECTS - 1 { REANIMATES } else { 1 });
                setting.set(PROJECTILE, self.projectile_of(id).map_or(0, |id| self.address(id)));
                effect.set(SETTING, setting.address());
                effects.push(effect.address());
                // The game keeps both as long as the forms.
                std::mem::forget((setting, effect));
            }
            assert!(!projectiles.is_empty());
            let setting: usize = GameForm { address: effects[0] }.at(SETTING);
            let form = self.address(id);
            let effects = Box::leak(effects.into_boxed_slice());
            // SAFETY: the places are those of `MagicItem` and `SpellItem`.
            unsafe {
                ((form + EFFECTS_OF_MAGIC) as *mut usize).write(effects.as_ptr() as usize);
                ((form + EFFECTS_OF_MAGIC + 0x10) as *mut u32).write(EFFECTS as u32);
                ((form + MAIN_EFFECT) as *mut usize).write(setting);
                if let Some(slot) = slot {
                    ((form + place) as *mut usize).write(self.address(slot.id));
                }
            }
        }
    }

    /// Lets all magic have only so many effects.
    pub fn set_effects(&self, count: u32) {
        const COUNT: usize = 0xa8;
        let spells = self.forms.spells.iter().map(|form| form.id);
        let potions = self.forms.ingestibles.iter().map(|form| form.id);
        for id in spells.chain(potions).chain(self.forms.enchantments.iter().map(|form| form.id)) {
            // SAFETY: the place is that of the count in `MagicItem`.
            unsafe { ((self.address(id) + COUNT) as *mut u32).write(count) };
        }
    }

    /// The projectile of made-up magic. Some has none.
    pub fn projectile_of(&self, magic: FormId) -> Option<FormId> {
        let count = self.forms.projectiles.len();
        let place = magic.0 as usize * 7919 % (count + count / 8);
        self.forms.projectiles.iter().nth(place).map(|form| form.id)
    }

    /// Where the game has a form.
    pub fn address(&self, id: FormId) -> usize {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    /// The number of the form at an address, or 0.
    pub fn id(&self, address: usize) -> FormId {
        if address == 0 { FormId(0) } else { *self.ids.get(&address).expect("the address of a form") }
    }
}

/// Reads what is at a place of a form.
pub trait At {
    fn at<T: Copy>(&self, place: usize) -> T;
}

impl At for GameForm {
    fn at<T: Copy>(&self, place: usize) -> T {
        // SAFETY: tests only ask for what is there.
        unsafe { self.get(place) }
    }
}

/// A plugin with these records, which is not packed.
fn contents(records: &[Raw]) -> Vec<u8> {
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    for Raw { tag, id, flags, version, data } in records {
        contents.extend(tag.0);
        let head = [data.len() as u32, *flags, *id, 0, (*version).into()];
        contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
        contents.extend(data);
    }
    contents
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// The official plugins in their order and one that is made up, with the records of each.
fn records() -> (Vec<Plugin>, Vec<Vec<Raw>>) {
    fn read(items: Items<'_>, records: &mut Vec<Raw>) {
        /// The flags of a record that only changes a part of a form, and of a packed one, which ours are not.
        const PARTIAL: u32 = 0x4000;
        const IS_PACKED: u32 = 0x4_0000;

        for item in items {
            match item.unwrap() {
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if !READ.contains(&tag)) => {}
                Item::Group(group) => read(group.items, records),
                Item::Record(record) if record.flags & PARTIAL != 0 => {}
                Item::Record(record) => {
                    // Scripts need a machine, texts are in other files, and templates need parts. Nobody asks for them.
                    const LEFT_OUT: [&[u8; 4]; 8] =
                        [b"VMAD", b"FULL", b"DESC", b"OBTE", b"OBTF", b"OBTS", b"STOP", b"ONAM"];
                    let data = record.data().unwrap();
                    let parts = Fields::new(&data).map(Result::unwrap);
                    let parts = parts.filter(|part| !LEFT_OUT.contains(&&part.tag.0));
                    let data = parts.flat_map(|part| field(&part.tag.0, part.data)).collect();
                    let (tag, id, flags) = (record.tag, record.id, record.flags & !IS_PACKED);
                    records.push(Raw { tag, id, flags, version: record.version, data });
                }
            }
        }
    }

    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().filter_map(|path| {
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let is_official =
            name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on));
        if !is_official {
            return None;
        }
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        contents.insert(name.clone(), data);
        Some(Found { name, written, header })
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let without_header = |plugin: &Plugin| Plugin { header: Header::default(), ..plugin.clone() };
    let mut plugins: Vec<_> = order.plugins().iter().map(without_header).collect();
    let mut all: Vec<_> = plugins
        .iter()
        .map(|plugin| {
            let mut records = Vec::new();
            read(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
            records
        })
        .collect();
    let count = plugins.iter().filter(|plugin| matches!(plugin.slot, Slot::Normal(_))).count() as u8;
    assert_eq!(usize::from(count), plugins.len());
    let made_up = made_up(&all[0], u32::from(count) << 24 | 0x800);
    plugins.push(Plugin {
        name: "Made up".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(count),
        masters: (0..count).map(Slot::Normal).collect(),
    });
    all.push(made_up);
    (plugins, all)
}

/// The slot of the first plugin for what goes into one of both hands.
const EITHER_HAND: u32 = 0x1_3F44;

/// Magic, and weapons of kinds that the game has no more.
fn made_up(originals: &[Raw], first: u32) -> Vec<Raw> {
    let of_type = |tag: Tag| originals.iter().filter(move |record| record.tag == tag);
    let slots: Vec<_> = of_type(EquipSlot::TAG).map(|slot| slot.id).collect();
    let mut made = Vec::new();
    let mut next = first;
    let mut add = |tag: Tag, flags, version, data: Vec<u8>| {
        made.push(Raw { tag, id: next, flags, version, data });
        next += 1;
        next - 1
    };
    for index in 0..MAGIC {
        // Most can be cast: these are spells, and the others diseases and poisons.
        let kind = [0, 0, 0, 1, 0, 5][index as usize % 6];
        let numbers = [0, 0, kind, 0, index % 3, index % 5, 0, 0, 0].map(u32::to_le_bytes).concat();
        let slot = slots[index as usize * 5 % slots.len()].to_le_bytes();
        add(Spell::TAG, 0, 131, [field(b"ETYP", &slot), field(b"SPIT", &numbers)].concat());
    }
    for index in 0..MAGIC {
        // Not every potion has a slot of its own.
        let slot = slots[index as usize % slots.len()].to_le_bytes();
        let slot = if index % 3 == 0 { Vec::new() } else { field(b"ETYP", &slot) };
        add(Ingestible::TAG, 0, 131, [slot, field(b"ENIT", &[0; 20])].concat());
    }
    for index in 0..MAGIC {
        // A staff takes nothing but what is made for staffs.
        let kind = if index % 8 == 1 { 6 } else { 12 };
        let numbers = [0, 0, index % 3, 0, index % 5, kind, 0, 0, 0].map(u32::to_le_bytes).concat();
        let enchantment = add(Enchantment::TAG, 0, 131, field(b"ENIT", &numbers)).to_le_bytes();
        let slot = slots[index as usize * 5 % slots.len()].to_le_bytes();
        // Staffs with and without magic, daggers, bows, mines, and guns with flags that are rare.
        let weapons: Vec<_> = of_type(Weapon::TAG).filter(|weapon| weapon.version >= 131).collect();
        let original = weapons[index as usize * 37 % weapons.len()];
        for (kind, flags) in
            [(8, 0), (8, 0), (2, 0), (7, 0), (11, 0), (9, 1 << 13), (9, 1 << 22), (10, 1 << 23), (0, 1 << 15)]
        {
            let parts = Fields::new(&original.data).map(Result::unwrap);
            let data = parts.flat_map(|part| {
                let mut data = part.data.to_vec();
                if part.tag.0 == *b"ETYP" && [2, 8].contains(&kind) {
                    // These go into all kinds of places, above all into either hand.
                    data = if index % 2 == 0 { EITHER_HAND.to_le_bytes().to_vec() } else { slot.to_vec() };
                }
                if part.tag.0 == *b"DNAM" {
                    /// Where the record has the flags and the kind.
                    const FLAGS: usize = 48;
                    const KIND: usize = 54;
                    data[KIND] = kind;
                    let old = u32::from_le_bytes(data[FLAGS..FLAGS + 4].try_into().unwrap());
                    data[FLAGS..FLAGS + 4].copy_from_slice(&(old | flags).to_le_bytes());
                }
                field(&part.tag.0, &data)
            });
            let has_magic = kind == 8 && index % 4 != 0;
            let mut data: Vec<_> = data.collect();
            if has_magic {
                data.splice(0..0, field(b"EITM", &enchantment));
            }
            add(Weapon::TAG, original.flags, original.version, data);
        }
    }
    made
}
