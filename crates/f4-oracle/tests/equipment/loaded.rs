//! The forms of the owner's plugins, as the port and the game have them.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use f4_formats::plugin::{self, Fields, Header, Item, Items, Record, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    actor_value::ActorValue,
    body::BodyParts,
    camera::Zoom,
    combat::{DamageType, EquipSlot},
    component::Component,
    equipment::{AimModel, Ammo, Armor, Weapon},
    explosion::Explosion,
    footstep::Footstep,
    global::Global,
    item::{Book, Holotape, Key, MiscItem},
    keyword::Keyword,
    leveled::LeveledItem,
    light::Light,
    list::{DefaultObject, DefaultObjects, Outfit},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::{Enchantment, Ingestible, Ingredient, MagicEffect, Spell},
    part::Part,
    projectile::Projectile,
    race::Race,
    sound::Sound,
};
use f4_oracle::{data, game::Game, records::GameForm};

use super::{Address, locked, read, write, zeros};

/// The types of records that are read for these tests.
const READ: [Tag; 29] = [
    Sound::TAG,
    ActorValue::TAG,
    Keyword::TAG,
    Global::TAG,
    DamageType::TAG,
    EquipSlot::TAG,
    Component::TAG,
    AimModel::TAG,
    Zoom::TAG,
    Explosion::TAG,
    Projectile::TAG,
    MagicEffect::TAG,
    Spell::TAG,
    Enchantment::TAG,
    Ingestible::TAG,
    MiscItem::TAG,
    Ammo::TAG,
    Part::TAG,
    Weapon::TAG,
    Armor::TAG,
    Book::TAG,
    Holotape::TAG,
    Key::TAG,
    Light::TAG,
    LeveledItem::TAG,
    Outfit::TAG,
    Footstep::TAG,
    BodyParts::TAG,
    Race::TAG,
];

/// The types of which only the port needs to know.
const OURS: [Tag; 3] = [DefaultObject::TAG, DefaultObjects::TAG, Ingredient::TAG];

/// See the module.
pub struct Loaded {
    pub forms: Forms,
    /// The addresses of the forms in the game, by number.
    pub addresses: HashMap<u32, Address>,
}

/// A record with the numbers that it has in its plugin.
struct Raw {
    tag: Tag,
    id: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// What the stand-ins for functions of the game know.
static KNOWN: Mutex<Known> = Mutex::new(Known { addresses: BTreeMap::new(), labels: BTreeMap::new(), plugin: None });

/// See [`KNOWN`].
struct Known {
    addresses: BTreeMap<u32, Address>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<u32, Vec<Address>>,
    /// The plugin of the record that the game reads or links.
    plugin: Option<&'static Plugin>,
}

/// The address of a form in the game, or 0.
pub extern "win64" fn form_of_number(number: u32) -> Address {
    locked(&KNOWN).addresses.get(&number).copied().unwrap_or(0)
}

extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
    /// The numbers of built-in forms.
    const BUILT_IN: u32 = 0x7ff;
    if let Some(plugin) = locked(&KNOWN).plugin.filter(|_| *number > BUILT_IN) {
        *number = plugin.form_id(*number).0;
    }
}

extern "win64" fn to_number_of_file(file: usize, number: &mut u32) {
    to_running_number(number, file);
}

extern "win64" fn place_of_label(label: Address, kind: u32) -> u16 {
    let known = locked(&KNOWN);
    let place = known.labels.get(&kind).and_then(|labels| labels.iter().position(|other| *other == label));
    place.map_or(u16::MAX, |place| place.try_into().unwrap())
}

extern "win64" fn label_at(kind: u32, place: u16) -> Address {
    locked(&KNOWN).labels.get(&kind).and_then(|labels| labels.get(usize::from(place)).copied()).unwrap_or(0)
}

extern "win64" fn nothing() -> usize {
    0
}

impl Loaded {
    /// Lets the game read all forms when this is first asked for.
    pub fn of(game: &mut Game) -> &'static Self {
        static LOADED: OnceLock<Loaded> = OnceLock::new();
        let functions: [(usize, *const c_void); 13] = [
            // `TESForm::GetFormByNumericID` and `AddCompileIndex`.
            (0x1_4015_2c90, form_of_number as *const c_void),
            (0x1_4015_49f0, to_running_number as *const c_void),
            // `TESFile::GetIndexFile` and `AdjustFormIDFileIndex`.
            (0x1_4012_f980, nothing as *const c_void),
            (0x1_4013_1fa0, to_number_of_file as *const c_void),
            // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
            (0x1_4056_8ff0, place_of_label as *const c_void),
            (0x1_4056_9070, label_at as *const c_void),
            // What a race tells about its animations, `TESRace::ReadFacialBoneRegions`, and
            // `TESDataHandler::AddFormToDataHandler`.
            (0x1_4060_7ff0, nothing as *const c_void),
            (0x1_4003_0600, nothing as *const c_void),
            (0x1_4003_0420, nothing as *const c_void),
            (0x1_4003_01e0, nothing as *const c_void),
            (0x1_4003_07b0, nothing as *const c_void),
            (0x1_4060_5ad0, nothing as *const c_void),
            (0x1_4010_e850, nothing as *const c_void),
        ];
        for (address, function) in functions {
            // SAFETY: the signatures are those of the originals, or nothing is read of them.
            unsafe { game.replace(address, function) };
        }
        LOADED.get_or_init(|| Self::new(game))
    }

    #[track_caller]
    pub fn address(&self, id: FormId) -> Address {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    fn new(game: &Game) -> Self {
        /// The function that links a form.
        const LINK_FORM: usize = 0x1_4015_2bc0;
        const IS_TEMPORARY: u32 = 0x4000;
        const ID: usize = 0x14;
        const FLAGS: usize = 0x10;

        // The list of default objects is made when it is first asked for, which does not work later.
        super::call!(game, 0x1_4006_b2a0, fn() -> Address);
        for form in game.actor_values() {
            locked(&KNOWN).addresses.insert(read(form.address, ID), form.address);
        }
        let (plugins, records) = records();
        let plugins: &'static [Plugin] = Vec::leak(plugins);
        let mut forms = Forms::default();
        // The last record of each form counts.
        let mut last: BTreeMap<FormId, (&'static Plugin, &Raw)> = BTreeMap::new();
        for (plugin, records) in plugins.iter().zip(&records) {
            forms.load(plugin, &contents(records), None).unwrap();
            last.extend(records.iter().map(|record| (plugin.form_id(record.id), (plugin, record))));
        }
        // The game looks for some of the others while it reads a form.
        let order = |tag| READ.iter().position(|other| *other == tag);
        let mut last: Vec<_> = last.into_iter().collect();
        last.retain(|(_, (_, record))| READ.contains(&record.tag));
        last.sort_by_key(|(_, (_, record))| order(record.tag));
        for (id, (plugin, record)) in &last {
            let existing = {
                let mut known = locked(&KNOWN);
                known.plugin = Some(plugin);
                known.addresses.get(&id.0).copied()
            };
            let form = match existing {
                Some(address) => {
                    game.load_form_again(&GameForm { address }, record.tag, record.version, &record.data);
                    address
                }
                None => game.load_form_with(record.tag, record.flags, record.version, &record.data).address,
            };
            write(form, ID, id.0);
            write(form, FLAGS, read::<u32>(form, FLAGS) & !IS_TEMPORARY);
            let mut known = locked(&KNOWN);
            known.addresses.insert(id.0, form);
            if let Some(keyword) = forms.keywords.get(*id) {
                known.labels.entry(keyword.data.kind as u32).or_default().push(form);
            }
        }
        for (id, (plugin, _)) in &last {
            let form = {
                let mut known = locked(&KNOWN);
                known.plugin = Some(plugin);
                known.addresses[&id.0]
            };
            // SAFETY: the signature is that of the original.
            let link = unsafe { game.function::<unsafe extern "win64" fn(Address)>(LINK_FORM) };
            // SAFETY: the form was made by the game.
            game.with_actor_values(|| unsafe { link(form) });
        }
        let mut known = locked(&KNOWN);
        known.plugin = None;
        let addresses = known.addresses.iter().map(|(&id, &form)| (id, form)).collect();
        Self { forms, addresses }
    }
}

/// An object full of zeros where the game has the one with all forms.
pub fn all_forms() -> Address {
    static ALL: OnceLock<Address> = OnceLock::new();
    *ALL.get_or_init(|| zeros(0x1020))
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

fn field(tag: Tag, data: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(data.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], data].concat();
    };
    [&tag.0[..], &size.to_le_bytes(), data].concat()
}

/// Whether a field has a text, of which the plugin only has the number.
fn is_text(record: Tag, field: Tag) -> bool {
    match &field.0 {
        b"FULL" | b"DESC" => true,
        b"ONAM" => record == Ammo::TAG,
        b"ANAM" => record == ActorValue::TAG,
        b"DNAM" => record == MagicEffect::TAG,
        _ => false,
    }
}

/// A text in place of the number of one.
fn made_up_text(record: Tag, number: &[u8]) -> Vec<u8> {
    const WORDS: [&str; 7] = ["Grip", "grip", "Steel", "Oil", "", "Long Barrel", "Zweihänder"];
    let number = number.iter().fold(7_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(u32::from(*byte)));
    let start = match number % 5 {
        // Some descriptions of effects are the name of a number.
        0 if record == MagicEffect::TAG => "%",
        1 if record == MagicEffect::TAG => "$",
        _ => "",
    };
    let word = WORDS[number as usize % WORDS.len()];
    if word.is_empty() {
        return format!("{start}\0").into_bytes();
    }
    format!("{start}{word} {} <mag> <dur>\0", number / 7 % 40).into_bytes()
}

/// The official plugins of the owner in their order, with the records of each that are read here.
fn records() -> (Vec<Plugin>, Vec<Vec<Raw>>) {
    fn read(items: Items<'_>, records: &mut Vec<Raw>) {
        /// The flag of a record that only changes a part of a form.
        const PARTIAL: u32 = 0x4000;
        for item in items {
            match item.unwrap() {
                Item::Group(group) => read(group.items, records),
                Item::Record(record)
                    if record.flags & PARTIAL != 0 || ![&READ[..], &OURS].concat().contains(&record.tag) => {}
                Item::Record(record) => {
                    // Scripts need a machine.
                    let data = record.data().unwrap();
                    let parts = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
                    let data = parts.flat_map(|part| match is_text(record.tag, part.tag) {
                        true => field(part.tag, &made_up_text(record.tag, part.data)),
                        false => field(part.tag, part.data),
                    });
                    let (tag, id, flags) = (record.tag, record.id, record.flags & !Record::COMPRESSED);
                    records.push(Raw { tag, id, flags, version: record.version, data: data.collect() });
                }
            }
        }
    }

    let is_official = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_str().unwrap();
        name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on))
    };
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().filter(is_official).map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    // The texts are in the records now, where these say that they are not.
    let without_header = |plugin: &Plugin| Plugin { header: Header::default(), ..plugin.clone() };
    let plugins: Vec<_> = order.plugins().iter().map(without_header).collect();
    assert!(plugins.iter().all(|plugin| matches!(plugin.slot, Slot::Normal(_))));
    let records = plugins.iter().map(|plugin| {
        let mut records = Vec::new();
        read(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
        records
    });
    let records = records.collect();
    (plugins, records)
}
