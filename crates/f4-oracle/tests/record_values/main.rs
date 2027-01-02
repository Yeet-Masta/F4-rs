//! Lets the game's own code read records, and compares what it understands with the port.

mod acoustics;
mod actor_values;
mod added;
mod aim_models;
mod body;
mod cameras;
mod cells;
mod combat_styles;
mod conditions;
mod default_objects;
mod dialogue;
mod draws;
mod effects;
mod equipment;
mod factions;
mod form_numbers;
mod furnishings;
mod head_parts;
mod instances;
mod items;
mod labels;
mod land;
mod landscape;
mod leveled;
mod levels;
mod lights;
mod linked;
mod loading_screens;
mod locations;
mod looks;
mod magic;
mod materials;
mod models;
mod music;
mod navigation;
mod numbered;
mod packages;
mod parts;
mod people;
mod perks;
mod placed;
mod projectiles;
mod quests;
mod races;
mod regions;
mod scenes;
mod simple;
mod sounds;
mod story;
mod templates;
mod usable;
mod vitals;
mod water;
mod weather;
mod worlds;

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    fs,
    sync::{LazyLock, Once},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormType, Link,
    cell::Cell,
    land::Land,
    load_order::{Plugin, Slot},
    navigation::Navigation,
    placed::{PlacedGrenade, PlacedHazard, PlacedMissile, PlacedObject, PlacedPerson},
    record::Origin,
    store::Stored,
    world::World,
};
use f4_oracle::{data, game::game, records::GameForm};

/// Reads a record and leaves links as they are in it, as the game does at first.
fn read<T: FormType>(version: u16, data: &[u8], old: Option<&Form<T>>) -> Form<T> {
    with_origin(|origin| Form::read(&Record::new(T::TAG, 0x800, version, data), origin, old).unwrap().0)
}

/// Does something as if a record were in a plugin with the greatest number of others before it.
fn with_origin<R>(action: impl FnOnce(Origin<'_>) -> R) -> R {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    action(Origin { plugin: &plugin, texts: None })
}

/// Gives the records of the owner's plugins to `use_record`, except those in groups of types that are not `wanted`.
fn each_record(wanted: impl Fn(Tag) -> bool, mut use_record: impl FnMut(&Record<'_>)) {
    static CONTENTS: LazyLock<Vec<Vec<u8>>> =
        LazyLock::new(|| data::files("esm").into_iter().map(|path| fs::read(path).unwrap()).collect());

    fn visit(items: Items<'_>, wanted: &impl Fn(Tag) -> bool, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => use_record(&record),
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if !wanted(tag)) => {}
                Item::Group(group) => visit(group.items, wanted, use_record),
            }
        }
    }
    for contents in &*CONTENTS {
        visit(plugin::read(contents).unwrap().1, &wanted, &mut use_record);
    }
}

fn field(tag: Tag, value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], value].concat();
    };
    [&tag.0, &size.to_le_bytes()[..], value].concat()
}

/// Versions of the editor's format that some records are read differently for.
const VERSIONS: [u16; 8] = [20, 33, 34, 45, 70, 90, 100, 131];

/// What is special about records of the types that a module tests. Each module has its own, so that tests for two
/// types need not change the same file.
struct Special {
    /// How long a field is in a version, if that differs. With another length, the original damages the last number or
    /// reads what is behind the field in memory.
    size_in_version: fn(record: Tag, field: Tag, version: u16, size: usize) -> Option<usize>,
    /// The first version of a record that the port reads all of.
    least_version: fn(Tag) -> u16,
    /// The shortest record that the original reads.
    least: fn(Tag) -> Vec<u8>,
}

impl Special {
    const NONE: Self = Self { size_in_version: |_, _, _, _| None, least_version: |_| 0, least: |_| Vec::new() };
}

/// That of all modules. A new module needs a line here.
const SPECIAL: &[Special] = &[
    acoustics::SPECIAL,
    actor_values::SPECIAL,
    aim_models::SPECIAL,
    body::SPECIAL,
    cameras::SPECIAL,
    cells::SPECIAL,
    combat_styles::SPECIAL,
    conditions::SPECIAL,
    default_objects::SPECIAL,
    dialogue::SPECIAL,
    effects::SPECIAL,
    equipment::SPECIAL,
    factions::SPECIAL,
    furnishings::SPECIAL,
    head_parts::SPECIAL,
    items::SPECIAL,
    labels::SPECIAL,
    land::SPECIAL,
    landscape::SPECIAL,
    leveled::SPECIAL,
    lights::SPECIAL,
    loading_screens::SPECIAL,
    locations::SPECIAL,
    magic::SPECIAL,
    materials::SPECIAL,
    models::SPECIAL,
    music::SPECIAL,
    navigation::SPECIAL,
    packages::SPECIAL,
    parts::SPECIAL,
    people::SPECIAL,
    perks::SPECIAL,
    placed::SPECIAL,
    projectiles::SPECIAL,
    quests::SPECIAL,
    races::SPECIAL,
    regions::SPECIAL,
    scenes::SPECIAL,
    simple::SPECIAL,
    sounds::SPECIAL,
    story::SPECIAL,
    usable::SPECIAL,
    water::SPECIAL,
    weather::SPECIAL,
    worlds::SPECIAL,
];

fn size_in_version(record: Tag, field: Tag, version: u16, size: usize) -> Option<usize> {
    SPECIAL.iter().find_map(|special| (special.size_in_version)(record, field, version, size))
}

fn least_version(tag: Tag) -> u16 {
    SPECIAL.iter().map(|special| (special.least_version)(tag)).max().unwrap()
}

fn least(tag: Tag) -> Vec<u8> {
    SPECIAL.iter().flat_map(|special| (special.least)(tag)).collect()
}

/// The version and the fields of real records for [`compare`].
fn records_to_change<T: FormType>() -> Vec<(u16, Vec<u8>)> {
    let mut records = Vec::new();
    let placed = [PlacedObject::TAG, PlacedPerson::TAG, PlacedGrenade::TAG, PlacedMissile::TAG, PlacedHazard::TAG];
    let mut seen = BTreeMap::new();
    each_record(
        |tag| {
            tag == T::TAG
                || tag == Tag(*b"QUST")
                || (tag == World::TAG && [Cell::TAG, Land::TAG, Navigation::TAG].contains(&T::TAG))
                || ([Cell::TAG, World::TAG].contains(&tag) && placed.contains(&T::TAG))
        },
        |record| {
            if record.tag != T::TAG {
                return;
            }
            // Another test compares the scripts, which need a machine to run them.
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
            let fields: Vec<_> = fields.collect();
            // Another test has all of these. Here, the first ones with each field are enough, and a few more.
            if T::TAG == PlacedObject::TAG {
                let mut is_rare = |part: &plugin::Field<'_>| {
                    let count = seen.entry(part.tag.0).or_insert(0_u32);
                    *count += 1;
                    *count <= 60
                };
                if fields.iter().filter(|&part| is_rare(part)).count() == 0 && !seen[b"NAME"].is_multiple_of(128) {
                    return;
                }
            }
            records
                .push((record.version, fields.iter().flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>()));
        },
    );
    records
}

/// Whether the tests take all that the plugins have, and not only a share of what takes long: if `F4_ALL_RECORDS` is
/// set.
fn takes_all() -> bool {
    std::env::var_os("F4_ALL_RECORDS").is_some()
}

/// About how many bytes the records of a type have at most that [`compare`] reads, and how many those that it changes.
const READ_BYTES: usize = 1 << 23;
const CHANGED_BYTES: usize = 1 << 19;

/// Lets the game and the port read all records of a type, and changed ones: of other versions, with other
/// numbers, and with fields that end too early. Each is read for a new form and for one that had another record.
/// `same` compares the results. `text` names the fields that keep their contents, and `rare`
/// short ones that few or none of the owner's records have.
///
/// Then it compares the forms as they are when all plugins are read.
fn compare<T: Stored>(
    text: &[&[u8; 4]],
    rare: &[&[u8; 4]],
    can_be_short: bool,
    mut same: impl FnMut(&Form<T>, &GameForm),
) {
    compare_records(text, rare, can_be_short, &mut same);
    linked::compare(same);
}

/// The first part of [`compare`], for types that are not read with all plugins.
fn compare_records<T: FormType>(
    text: &[&[u8; 4]],
    rare: &[&[u8; 4]],
    can_be_short: bool,
    mut same: impl FnMut(&Form<T>, &GameForm),
) {
    // So many forms would reach numbers that the owner's plugins have, which other tests load. These are higher, and
    // still of the first plugin.
    static NUMBERED: Once = Once::new();
    NUMBERED.call_once(|| game().number_forms_from(0xa0_0000));

    let text: Vec<_> = text.iter().map(|&&tag| Tag(tag)).chain([Tag(*b"EDID")]).collect();
    let load = |version, data: &[u8]| game().load_form(T::TAG, version, data);
    let least = least(T::TAG);
    let mut old = (read::<T>(131, &least, None), load(131, &least));
    if can_be_short {
        same(&old.0, &old.1);
    }
    let mut check = |version, data: &[u8]| {
        let new = load(version, data);
        same(&read(version, data, None), &new);
        old.0 = read(version, data, Some(&old.0));
        game().load_form_again(&old.1, T::TAG, version, data);
        same(&old.0, &old.1);
    };

    let mut random = Random::new(1);
    let mut count = 0;
    let records = records_to_change::<T>();
    let least_version = least_version(T::TAG);
    // Also the versions right before and after a change.
    let mut versions = VERSIONS.to_vec();
    let tags: BTreeSet<_> =
        records.iter().flat_map(|(_, data)| Fields::new(data).map(|part| part.unwrap().tag.0)).collect();
    for version in 1..=131 {
        let sizes = |version| tags.iter().map(move |&tag| size_in_version(T::TAG, Tag(tag), version, 24));
        if !sizes(version).eq(sizes(version - 1)) {
            versions.extend([version - 1, version]);
        }
    }
    // More changes for types with few records.
    let rounds = 1 + 200 / records.len();
    let size: usize = records.iter().map(|(_, data)| data.len()).sum();
    let share = |bytes: usize| if takes_all() { 1 } else { (size / bytes).max(1) as u32 };
    let mut seen = BTreeMap::new();
    for (version, original) in &records {
        // Of types with very much in their records, only some are taken, and the first ones with each field.
        let is_rare = Fields::new(original).fold(false, |is_rare, part| {
            let count = seen.entry(part.unwrap().tag.0).or_insert(0);
            *count += 1;
            is_rare || *count <= 4
        });
        if !is_rare && random.below(share(READ_BYTES)) != 0 {
            continue;
        }
        check(*version, original);
        if !is_rare && random.below(share(CHANGED_BYTES)) != 0 {
            count += 1;
            continue;
        }
        for change in (1..=2 + u32::from(can_be_short)).cycle().take(3 * rounds) {
            let version = versions[random.below(versions.len() as u32) as usize].max(least_version);
            let mut data = Vec::new();
            for part in Fields::new(original) {
                let part = part.unwrap();
                // Another part of the test has old meshes.
                if part.tag == Tag(*b"NVNM") && version < 0x80 {
                    continue;
                }
                let mut value = part.data.to_vec();
                if let Some(size) = size_in_version(T::TAG, part.tag, version, value.len()) {
                    value.resize(size, 0);
                }
                if !text.contains(&part.tag) {
                    value.chunks_mut(4).for_each(|part| {
                        let bits = match random.below(3) {
                            0 => random.below(20),
                            1 => random.below(300),
                            _ => random.number(),
                        };
                        part.copy_from_slice(&bits.to_le_bytes()[..part.len()]);
                    });
                    if change == 3 {
                        value.truncate(random.below(value.len() as u32 / 4 + 1) as usize * 4);
                    }
                }
                data.extend(field(part.tag, &value));
            }
            for tag in rare {
                // A field that is too long would lose its last byte.
                let size = match *tag {
                    b"MODD" => 1,
                    b"EAMT" | b"UNAM" => 2,
                    _ => 4,
                };
                data.extend(field(Tag(**tag), &random.number().to_le_bytes()[..size]));
            }
            check(version, &data);
            count += 1;
        }
        count += 1;
    }
    println!("{} {count}", T::TAG);
    assert_ne!(count, 0);
}

/// Compares a made-up record.
fn compare_one<T: FormType>(version: u16, data: &[u8], same: impl Fn(&Form<T>, &GameForm)) {
    let theirs = game().load_form(T::TAG, version, data);
    let ours = read(version, data, None);
    same(&ours, &theirs);
    // Also what stays if a record without anything replaces it.
    let least = least(T::TAG);
    game().load_form_again(&theirs, T::TAG, version, &least);
    same(&read(version, &least, Some(&ours)), &theirs);
}

/// A link as the game has it: before it looks for the form, or after that in the second part of [`compare`].
fn raw<T>(link: Option<Link<T>>) -> u64 {
    link.map_or(0, |link| if linked::is_linked() { linked::target(link) } else { link.id.0 }.into())
}

/// The same where the game looks for the form while it reads the record. It reads the number as one of the first
/// plugin in the first part of [`compare`].
fn found<T>(link: Link<T>) -> u32 {
    if linked::is_linked() { linked::target(link) } else { link.id.0 & 0xff_ffff }
}

/// The number of a form that the game has found.
///
/// # Safety
///
/// There must be a form at the address.
unsafe fn number_at(address: usize) -> u32 {
    // In the second part of [`compare`], numbers are there instead of addresses.
    if linked::is_linked() {
        linked::number_of(address as u64) as u32
    } else {
        // SAFETY: the caller vouches for it, and all forms have their number there.
        unsafe { GameForm { address }.get(0x14) }
    }
}

fn raw_all<T>(links: &[Option<Link<T>>]) -> Vec<u64> {
    links.iter().copied().map(raw).collect()
}

/// The text at this offset.
///
/// If the game had the same text before in other case, it uses that.
fn text(form: &GameForm, offset: usize) -> String {
    // SAFETY: the callers know that there is one.
    unsafe { game().text(form.address + offset) }
}

/// The text that the game shows if a form has none is empty.
fn shown(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

/// The entries of a `BSTHashMap` in the game whose link to the next entry is at `next`.
///
/// # Safety
///
/// There must be one at the address.
unsafe fn map_entries(address: usize, next: usize) -> Vec<GameForm> {
    let map = GameForm { address };
    // SAFETY: the caller vouches for it. Only entries with a link are used.
    unsafe {
        let entries: usize = map.get(0x28);
        let count = if entries == 0 { 0 } else { map.get::<u32>(0xc) as usize };
        let all = (0..count).map(|place| GameForm { address: entries + place * (next + 8) });
        all.filter(|entry| entry.get::<usize>(next) != 0).collect()
    }
}

/// The names and values of a map, in the order of the names.
fn sorted<T>(values: impl IntoIterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut values: Vec<_> = values.into_iter().map(|(name, value)| (name.to_lowercase(), value)).collect();
    values.sort_by(|(name, _), (other, _)| name.cmp(other));
    values
}

/// Changes a part of a form in the port, and in the game with the `LoadPartial` at this address.
fn load_part<T: FormType>(
    ours: &Form<T>,
    theirs: &GameForm,
    load_partial: usize,
    version: u16,
    data: &[u8],
) -> Form<T> {
    let game = game();
    let record = Record::new(T::TAG, 0x800, version, data);
    // SAFETY: the signature is that of the original.
    game.with_record(&record, |plugin| unsafe {
        let load = game.function::<unsafe extern "win64" fn(usize, *mut c_void) -> bool>(load_partial);
        assert!(load(theirs.address, plugin));
    });
    with_origin(|origin| ours.read_part(&record, origin).unwrap().unwrap().0)
}

/// The items of a `BSSimpleList` at this offset, which are pointers.
fn list(form: &GameForm, offset: usize) -> Vec<GameForm> {
    let mut items = Vec::new();
    let mut place = form.address + offset;
    while place != 0 {
        // SAFETY: each part of the list has an item and the address of the next part.
        let [item, next]: [usize; 2] = unsafe { GameForm { address: place }.get(0) };
        items.extend((item != 0).then_some(GameForm { address: item }));
        place = next;
    }
    items
}

/// Finds what the game keeps for something in a map from pointers.
///
/// # Safety
///
/// There must be such a map at the address, and its values must have up to 8 bytes.
unsafe fn in_map(map: usize, key: usize) -> Option<GameForm> {
    let address = game().global::<u8>(map).addr();
    // SAFETY: the caller vouches for it.
    let entries = unsafe { map_entries(address, 0x10) };
    // SAFETY: each entry begins with the pointer.
    entries.into_iter().find(|entry| unsafe { entry.get::<usize>(0) } == key)
}

/// Asks the game for two stages with a function of a scene or a phase.
///
/// # Safety
///
/// The function must be for what is at the address.
unsafe fn stages(address: usize, function: usize) -> [u16; 2] {
    let [mut begin, mut end] = [0; 2];
    // SAFETY: the signature is that of the original.
    let read = unsafe { game().function::<unsafe extern "win64" fn(usize, &mut u16, &mut u16)>(function) };
    // SAFETY: the caller vouches for it.
    unsafe { read(address, &mut begin, &mut end) };
    [begin, end]
}

/// What the game has in an `ExtraDataList` by the number of its kind.
fn extra_data(list: usize, kind: u8) -> Option<GameForm> {
    const GET_BY_TYPE: usize = 0x1_4004_36a0;
    // SAFETY: the signature is that of the original.
    let address = unsafe { game().function::<unsafe extern "win64" fn(usize, u8) -> usize>(GET_BY_TYPE)(list, kind) };
    (address != 0).then_some(GameForm { address })
}

fn number_field(tag: &[u8; 4], values: &[u32]) -> Vec<u8> {
    field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
}

fn real_field(tag: &[u8; 4], values: &[f32]) -> Vec<u8> {
    number_field(tag, &values.iter().map(|value| value.to_bits()).collect::<Vec<_>>())
}
