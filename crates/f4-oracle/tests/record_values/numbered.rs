//! The records of all of the owner's plugins together, for functions of the game that follow links.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{LazyLock, Mutex, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin;
use f4_formats::plugin::{Fields, GroupKind, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    cell::Cell,
    class::Class,
    dialogue::Topic,
    global::Global,
    head::HeadPart,
    keyword::Keyword,
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    person::Person,
    quest::Quest,
    race::Race,
    world::World,
};
use f4_oracle::{data, game::Game, records::GameForm};

use crate::{field, number_field, real_field, with_origin};

/// The types of leveled lists.
pub const LISTS: [Tag; 3] = [LeveledItem::TAG, LeveledCharacter::TAG, LeveledSpell::TAG];

/// A record whose links to what this module is for have the numbers of the forms in [`records`]. Other links stay as
/// they are in the file.
pub struct Numbered {
    pub tag: Tag,
    pub id: u32,
    flags: u32,
    version: u16,
    pub data: Vec<u8>,
}

/// The last record of each form that the owner's plugins have, and some made-up leveled lists and people.
///
/// All forms have new numbers, as if they were in the first plugin. The game takes all numbers as such.
pub fn records() -> &'static [Numbered] {
    static RECORDS: LazyLock<Vec<Numbered>> = LazyLock::new(|| {
        let mut all = All::default();
        // The others build on the first one.
        let mut paths = data::files("esm");
        paths.sort_by_key(|path| !path.ends_with("Fallout4.esm"));
        let names: Vec<_> = paths.iter().map(|path| path.file_name().unwrap().to_str().unwrap()).collect();
        for (place, path) in paths.iter().enumerate() {
            let contents = std::fs::read(path).unwrap();
            let (header, items) = plugin::read(&contents).unwrap();
            let find = |name: &String| names.iter().position(|other| other.eq_ignore_ascii_case(name)).unwrap();
            let plugins: Vec<_> = header.masters.iter().map(find).chain([place]).collect();
            all.read(items, &plugins);
        }
        all.resolve();
        all.make_up_lists();
        all.make_up_classes();
        all.make_up_races();
        all.make_up_people();
        all.records
    });
    &RECORDS
}

/// The records as the port sees them.
pub fn forms() -> &'static Forms {
    static FORMS: LazyLock<Forms> = LazyLock::new(|| {
        let contents: Vec<_> = records().iter().flat_map(Numbered::bytes).collect();
        forms_of(&contents)
    });
    &FORMS
}

/// The forms of a plugin with these contents.
pub fn forms_of(contents: &[u8]) -> Forms {
    let contents = [b"TES4", &[0; 20][..], contents].concat();
    let mut forms = Forms::default();
    with_origin(|origin| forms.load(origin.plugin, &contents, None)).unwrap();
    forms
}

impl Numbered {
    /// A made-up record.
    pub fn new(tag: Tag, id: u32, data: Vec<u8>) -> Self {
        Self { tag, id, flags: 0, version: 131, data }
    }

    /// The record as a plugin has it.
    pub fn bytes(&self) -> Vec<u8> {
        let Self { tag, id, flags, version, data } = self;
        let head = [data.len() as u32, *flags, *id, 0, (*version).into()];
        let head = head.iter().flat_map(|number| number.to_le_bytes());
        tag.0.into_iter().chain(head).chain(data.iter().copied()).collect()
    }
}

#[derive(Default)]
struct All {
    records: Vec<Numbered>,
    /// The place of each form in `records`, by its plugin and the number in it.
    places: HashMap<(usize, u32), usize>,
    /// The plugins that the links of each record are about.
    plugins: Vec<Vec<usize>>,
}

/// Forms up to this one have the same number in all plugins.
const BUILT_IN: u32 = 0x7ff;

/// The number of a form that does not exist.
const MISSING: u32 = 0xff_ffff;

impl All {
    fn key(plugins: &[usize], id: u32) -> (usize, u32) {
        if id <= BUILT_IN {
            return (0, id);
        }
        (*plugins.get((id >> 24) as usize).unwrap_or(plugins.last().unwrap()), id & 0xff_ffff)
    }

    fn read(&mut self, items: Items<'_>, plugins: &[usize]) {
        /// The flag of a record that only changes a part of a form.
        const PARTIAL: u32 = 0x4000;
        /// The flag of a record that is packed, which ours are not.
        const IS_PACKED: u32 = 0x4_0000;

        for item in items {
            match item.unwrap() {
                // What is in rooms, and what people say, is in no leveled list.
                Item::Group(group)
                    if matches!(group.kind, GroupKind::Type(Cell::TAG | World::TAG | Quest::TAG | Topic::TAG)) => {}
                Item::Group(group) => self.read(group.items, plugins),
                Item::Record(record) if record.flags & PARTIAL != 0 || !Forms::has_type(record.tag) => {}
                Item::Record(record) => {
                    let key = Self::key(plugins, record.id);
                    let next = self.records.len();
                    let place = *self.places.entry(key).or_insert(next);
                    let id = if key.1 <= BUILT_IN { key.1 } else { BUILT_IN + 1 + place as u32 };
                    let data = record.data().unwrap().into_owned();
                    let numbered = Numbered {
                        tag: record.tag,
                        id,
                        flags: record.flags & !IS_PACKED,
                        version: record.version,
                        data,
                    };
                    if place == next {
                        self.records.push(numbered);
                        self.plugins.push(plugins.to_vec());
                    } else {
                        self.records[place] = numbered;
                        self.plugins[place] = plugins.to_vec();
                    }
                }
            }
        }
    }

    /// Gives links their new numbers.
    fn resolve(&mut self) {
        let ids: Vec<_> = self.records.iter().map(|record| (record.id, record.tag)).collect();
        for (record, plugins) in self.records.iter_mut().zip(&self.plugins) {
            let find = |id: u32| self.places.get(&Self::key(plugins, id)).map(|&place| ids[place]);
            let mut data = Vec::new();
            // Scripts need a machine to run them.
            let parts = Fields::new(&record.data).map(Result::unwrap);
            for part in parts.filter(|part| part.tag != Tag(*b"VMAD")) {
                let (numbers, rest) = part.data.as_chunks::<4>();
                let mut numbers = numbers.to_vec();
                let owner = numbers.first().and_then(|id| find(u32::from_le_bytes(*id)));
                if (record.tag, part.tag) == (Race::TAG, Tag(*b"TTEC")) {
                    data.extend(field(part.tag, &resolve_colors(part.data, record.version, &find)));
                    continue;
                }
                let links = match (&record.tag.0, &part.tag.0) {
                    (b"LVLI" | b"LVLN" | b"LVSP", b"LVLO") => 1..2,
                    (b"LVLI" | b"LVLN" | b"LVSP", b"LVLG" | b"LVSG") => 0..1,
                    // Each has a number behind it, which is done below.
                    (b"LVLI" | b"LVLN" | b"LVSP", b"LLKC") => 0..numbers.len(),
                    (b"NPC_" | b"RACE" | b"CLAS", b"PRPS") => 0..numbers.len(),
                    // A person has a global there, a faction a number.
                    (b"LVLI" | b"LVLN" | b"LVSP", b"COED") => {
                        0..if owner.is_some_and(|(_, tag)| tag == Person::TAG) { 2 } else { 1 }
                    }
                    (b"WEAP", b"LNAM") => 0..1,
                    (
                        b"NPC_",
                        b"TPLT" | b"LTPT" | b"LTPC" | b"RNAM" | b"CNAM" | b"ANAM" | b"HCLF" | b"BCLF" | b"FTST"
                        | b"ZNAM" | b"GNAM" | b"PFRN" | b"DOFT" | b"SOFT" | b"CRIF" | b"DPLT" | b"CSCR" | b"CS2K"
                        | b"CS2D" | b"PNAM" | b"HEAD" | b"ENAM",
                    ) => 0..1,
                    (b"NPC_", b"TPTA") => 0..13,
                    (b"NPC_" | b"RACE", b"APPR") => 0..numbers.len(),
                    (b"RACE", b"HEAD" | b"RPRM" | b"RPRF" | b"DFTM" | b"DFTF" | b"HCLF" | b"INAM" | b"JNAM") => 0..1,
                    (b"HDPT", b"HNAM") => 0..1,
                    (b"DOBJ", b"DNAM") => 1..numbers.len(),
                    _ => 0..0,
                };
                let step = if matches!(&part.tag.0, b"LLKC" | b"PRPS" | b"DNAM") { 2 } else { 1 };
                for number in numbers[links].iter_mut().step_by(step) {
                    *number = resolve_link(*number, &find);
                }
                data.extend(field(part.tag, &[numbers.as_flattened(), rest].concat()));
            }
            record.data = data;
        }
    }

    /// Adds classes with odd shares of health and action points.
    fn make_up_classes(&mut self) {
        let mut random = Random::new(3);
        for _ in 0..60 {
            let data = number_field(b"PRPS", &any_vitals(&mut random));
            let id = BUILT_IN + 1 + self.records.len() as u32;
            self.records.push(Numbered { tag: Class::TAG, id, flags: 0, version: 131, data });
        }
    }

    /// Adds races with other parts of the head, of which most do not say how faces can change.
    fn make_up_races(&mut self) {
        const COUNT: usize = 40;
        /// Where `DATA` has its flags, and the flag of races whose faces can change.
        const FLAGS: usize = 32;
        const CAN_CHANGE_FACE: u8 = 2;

        let mut random = Random::new(4);
        // Scars, of which a head can have several. The owner has none.
        let scars = [(); 3].map(|()| {
            let id = BUILT_IN + 1 + self.records.len() as u32;
            let data = [field(Tag(*b"DATA"), &[1]), number_field(b"PNAM", &[5])].concat();
            self.records.push(Numbered { tag: HeadPart::TAG, id, flags: 0, version: 131, data });
            id
        });
        let all_of = |tag: Tag| self.records.iter().filter(move |record| record.tag == tag);
        let originals: Vec<_> = all_of(Race::TAG).map(|record| (record.version, record.data.clone())).collect();
        // A few of each kind, so that some races have several of one.
        let mut kinds: HashMap<Vec<u8>, usize> = HashMap::new();
        let few_of_kind = |record: &&Numbered| {
            let mut fields = Fields::new(&record.data).map(Result::unwrap);
            let kind = fields.find(|part| part.tag.0 == *b"PNAM").map(|part| part.data.to_vec()).unwrap_or_default();
            let count = kinds.entry(kind).or_default();
            *count += 1;
            *count <= 8
        };
        let parts: Vec<_> =
            all_of(HeadPart::TAG).filter(few_of_kind).map(|record| record.id).chain([MISSING]).collect();
        let people: Vec<_> = all_of(Person::TAG).map(|record| record.id).collect();
        for place in 0..COUNT {
            let (version, original) = &originals[place % originals.len()];
            let has_sliders = random.below(4) == 0;
            let mut data = Vec::new();
            for part in Fields::new(original).map(Result::unwrap) {
                let mut value = part.data.to_vec();
                match &part.tag.0 {
                    b"MSID" | b"MSM0" | b"MSM1" if !has_sliders => continue,
                    b"DATA" if *version >= 109 && value.len() > FLAGS => value[FLAGS] |= CAN_CHANGE_FACE,
                    b"HEAD" => {
                        let scar = scars[random.below(scars.len() as u32) as usize];
                        data.extend(field(part.tag, &scar.to_le_bytes()));
                        // Some more, so that there are several of a kind.
                        for _ in 0..random.below(6) {
                            let part_of_head = parts[random.below(parts.len() as u32) as usize];
                            data.extend(field(part.tag, &part_of_head.to_le_bytes()));
                        }
                    }
                    _ => {}
                }
                data.extend(field(part.tag, &value));
            }
            let preset = people[random.below(people.len() as u32) as usize];
            data.extend(number_field([b"RPRM", b"RPRF"][place % 2], &[preset]));
            let id = BUILT_IN + 1 + self.records.len() as u32;
            self.records.push(Numbered { tag: Race::TAG, id, flags: 0, version: *version, data });
        }
    }

    /// Adds people who take other parts from other templates than the owner's do, some of which are missing.
    fn make_up_people(&mut self) {
        const COUNT: usize = 600;
        /// Not the flag of own sounds, which needs them.
        const FLAGS: u32 = !(1 << 8);

        let mut random = Random::new(2);
        let all_of = |tag: Tag| self.records.iter().filter(move |record| record.tag == tag);
        let originals: Vec<_> = all_of(Person::TAG).map(|record| (record.version, record.data.clone())).collect();
        let races: Vec<_> = all_of(Race::TAG).map(|record| record.id).collect();
        let classes: Vec<_> = all_of(Class::TAG).map(|record| record.id).collect();
        let lists: Vec<_> = all_of(LeveledCharacter::TAG).map(|record| record.id).collect();
        // Only earlier ones are templates, so that none is its own.
        let mut people: Vec<_> = all_of(Person::TAG).map(|record| record.id).collect();
        for _ in 0..COUNT {
            let (version, data) = &originals[random.below(originals.len() as u32) as usize];
            let flags = random.number() & FLAGS;
            let from_templates = random.number() as u16;
            let data = change(data, b"ACBS", |stats| {
                let old = u32::from_le_bytes(stats[..4].try_into().unwrap()) & !FLAGS;
                stats[..4].copy_from_slice(&(flags | old).to_le_bytes());
                stats[14..16].copy_from_slice(&from_templates.to_le_bytes());
            });
            // Colors of tints without the right number.
            let has_odd_colors = random.below(2) == 0;
            let data = change(&data, b"TEND", |tint| {
                if let Some(number) = tint.get_mut(5..7).filter(|_| has_odd_colors) {
                    number.copy_from_slice(&[0xfe, 0xfe]);
                }
            });
            let weapons = random.below(5) as u8;
            let data = change(&data, b"DNAM", |stats| stats[6] = weapons);
            let mut template = || match random.below(5) {
                0 => 0,
                1 => lists[random.below(lists.len() as u32) as usize],
                // Often one of those that are made up.
                2 => people[people.len() - 1 - random.below(200) as usize],
                3 => people[random.below(people.len() as u32) as usize],
                _ => MISSING,
            };
            let (base, parts) = (template(), [(); 13].map(|()| template()));
            // Most of these have templates, so that they have no sounds for others.
            let sounds_of = people[people.len() - 1 - random.below(people.len() as u32) as usize];
            let sounds_of = if random.below(3) == 0 { number_field(b"CSCR", &[sounds_of]) } else { Vec::new() };
            let race = races[random.below(races.len() as u32) as usize];
            let race = if random.below(2) == 0 { number_field(b"RNAM", &[race]) } else { Vec::new() };
            let data = [
                data,
                race,
                sounds_of,
                number_field(b"TPLT", &[base]),
                number_field(b"TPTA", &parts),
                number_field(b"GNAM", &[random.below(9)]),
                number_field(b"NAM8", &[random.below(5)]),
                number_field(b"CNAM", &[classes[classes.len() - 1 - random.below(80) as usize]]),
                number_field(b"PRPS", &any_vitals(&mut random)),
            ];
            let id = BUILT_IN + 1 + self.records.len() as u32;
            people.push(id);
            let data = data.concat();
            self.records.push(Numbered { tag: Person::TAG, id, flags: 0, version: *version, data });
        }
    }

    /// Adds leveled lists with all that the original can do, also what the owner's lists do not have.
    fn make_up_lists(&mut self) {
        const COUNT: usize = 600;

        let mut random = Random::new(1);
        // One form of each type, and more of those that lists are about.
        let mut one_of_each: HashMap<Tag, u32> = HashMap::new();
        for record in &self.records {
            one_of_each.entry(record.tag).or_insert(record.id);
        }
        let mut one_of_each: Vec<_> = one_of_each.into_values().collect();
        one_of_each.sort_unstable();
        one_of_each.push(MISSING);
        let all_of = |tag: Tag| -> Vec<u32> {
            self.records.iter().filter(|record| record.tag == tag).map(|record| record.id).collect()
        };
        let [weapons, people, globals] = [Tag(*b"WEAP"), Person::TAG, Global::TAG].map(all_of);
        let keywords = all_of(Keyword::TAG);
        // Mods can write any number into a global.
        let odd_values = [-1.0, 7.9, 100.0, 300.0, 3e9, 1e30, f32::INFINITY, f32::NAN];
        let odd_globals: Vec<_> = odd_values
            .into_iter()
            .map(|value| {
                let id = BUILT_IN + 1 + self.records.len() as u32;
                let data = real_field(b"FLTV", &[value]);
                self.records.push(Numbered { tag: Global::TAG, id, flags: 0, version: 131, data });
                id
            })
            .collect();
        let any = |random: &mut Random, ids: &[u32]| ids[random.below(ids.len() as u32) as usize];
        let first = BUILT_IN + 1 + self.records.len() as u32;
        for place in 0..COUNT as u32 {
            let mut data = Vec::new();
            data.extend(field(Tag(*b"LVLD"), &[[0, 0, 10, 60][random.below(4) as usize]]));
            data.extend(field(Tag(*b"LVLM"), &[[0, 0, 1, 3, 9][random.below(5) as usize]]));
            data.extend(field(Tag(*b"LVLF"), &[random.below(8) as u8]));
            for tag in [b"LVLG", b"LVSG"] {
                if random.below(4) == 0 {
                    let globals = if random.below(2) == 0 { &globals } else { &odd_globals };
                    data.extend(number_field(tag, &[any(&mut random, globals)]));
                }
            }
            if random.below(3) == 0 {
                data.extend(field(Tag(*b"ONAM"), [b"Loot\0", b"More\0"][random.below(2) as usize]));
            }
            let chances: Vec<_> =
                (0..random.below(4)).flat_map(|_| [any(&mut random, &keywords[..3]), random.below(101)]).collect();
            if !chances.is_empty() {
                data.extend(number_field(b"LLKC", &chances));
            }
            for _ in 0..random.below(8) {
                let form = match random.below(6) {
                    // Only earlier ones, so that none leads back to itself.
                    0 | 1 if place > 0 => first + random.below(place),
                    2 => any(&mut random, &weapons),
                    3 => any(&mut random, &people),
                    // So few that some are there twice.
                    4 => any(&mut random, &weapons[..3]),
                    _ => any(&mut random, &one_of_each),
                };
                let level = random.below(5) * random.below(12);
                let [count, chance] = [[0, 1, 1, 2, 5], [0, 0, 0, 20, 99]].map(|all| all[random.below(5) as usize]);
                data.extend(number_field(b"LVLO", &[level, form, count | chance << 16]));
                if random.below(3) == 0 {
                    let owner = [0, MISSING, people[0], people[1]][random.below(4) as usize];
                    let global = [0, MISSING, globals[0], globals[1]][random.below(4) as usize];
                    let health = [1.0_f32, 1.0, 0.5][random.below(3) as usize];
                    data.extend(number_field(b"COED", &[owner, global, health.to_bits()]));
                }
            }
            let tag = LISTS[random.below(3) as usize];
            self.records.push(Numbered { tag, id: first + place, flags: 0, version: 131, data });
        }
    }
}

/// Actor values for health and action points, as `PRPS` has them, of which some are missing or odd.
fn any_vitals(random: &mut Random) -> Vec<u32> {
    const IDS: [u32; 2] = [724, 725];
    let odd = [-3.0, 0.0, 0.7, 1.0, 40_000.5, 3e9, f32::NAN];
    let mut values = Vec::new();
    for id in IDS {
        let value = match random.below(5) {
            0 => continue,
            1 => odd[random.below(odd.len() as u32) as usize],
            _ => random.below(12) as f32,
        };
        values.extend([id, value.to_bits()]);
    }
    values
}

/// The new number of the form that a link leads to.
fn resolve_link(link: [u8; 4], find: impl Fn(u32) -> Option<(u32, Tag)>) -> [u8; 4] {
    let old = u32::from_le_bytes(link);
    // No record has to define the forms that are built in.
    let missing = if old <= BUILT_IN { old } else { MISSING };
    find(old).map_or(missing, |(id, _)| id).to_le_bytes()
}

/// Gives the colors of a tint their new numbers.
fn resolve_colors(data: &[u8], version: u16, find: impl Fn(u32) -> Option<(u32, Tag)>) -> Vec<u8> {
    let size = if version < 0x6e { 10 } else { 14 };
    let mut data = data.to_vec();
    for color in data.chunks_exact_mut(size) {
        let (link, _) = color.split_first_chunk_mut().unwrap();
        *link = resolve_link(*link, &find);
    }
    data
}

/// Changes a part of a field that has this tag.
fn change(data: &[u8], tag: &[u8; 4], change: impl Fn(&mut [u8])) -> Vec<u8> {
    let changed = Fields::new(data).map(Result::unwrap).flat_map(|part| {
        let mut value = part.data.to_vec();
        if part.tag == Tag(*tag) {
            change(&mut value);
        }
        field(part.tag, &value)
    });
    changed.collect()
}

/// The addresses of forms in the game, by their numbers in [`records`].
static ADDRESSES: Mutex<Option<HashMap<u32, usize>>> = Mutex::new(None);

/// Forms of the game that know each other.
pub struct GameForms {
    addresses: HashMap<u32, usize>,
    ids: HashMap<usize, u32>,
}

impl GameForms {
    /// Lets the game read the records of types that `is_read` names, and make empty forms for all others. Their links
    /// are still numbers.
    pub fn load(game: &Game, is_read: impl Fn(Tag) -> bool) -> Self {
        Self::load_records(game, records(), is_read)
    }

    /// The same for other records than those of [`records`].
    pub fn load_records(game: &Game, records: &[Numbered], is_read: impl Fn(Tag) -> bool) -> Self {
        let mut forms = Self { addresses: HashMap::new(), ids: HashMap::new() };
        for Numbered { tag, id, flags, version, data } in records {
            let form = if is_read(*tag) {
                Some(game.load_form_with(*tag, *flags, *version, data))
            } else {
                game.create_form(*tag)
            };
            if let Some(form) = form {
                forms.addresses.insert(*id, form.address);
                forms.ids.insert(form.address, *id);
            }
        }
        forms
    }

    pub fn get(&self, id: u32) -> Option<GameForm> {
        self.addresses.get(&id).map(|&address| GameForm { address })
    }

    /// Lets a form that the game already had take the place of the one with this number.
    pub fn replace(&mut self, id: u32, form: &GameForm) {
        self.addresses.insert(id, form.address);
        self.ids.insert(form.address, id);
    }

    /// Lets a form of the game count as none.
    pub fn take_for_none(&mut self, form: &GameForm) {
        self.ids.insert(form.address, 0);
    }

    /// The number of the form at an address, or 0 if there is none.
    pub fn id(&self, address: usize) -> FormId {
        FormId(if address == 0 { 0 } else { self.ids[&address] })
    }

    /// Does something while the game finds these forms by their numbers.
    pub fn with_numbers<R>(&self, game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
        const FORM_OF_NUMBER: usize = 0x1_4015_2c90;

        extern "win64" fn form_of_number(number: u32) -> usize {
            let addresses = ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner);
            addresses.as_ref().and_then(|addresses| addresses.get(&number).copied()).unwrap_or(0)
        }
        *ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.addresses.clone());
        // SAFETY: the signature is that of `TESForm::GetFormByNumericID`.
        unsafe { game.with_replaced(FORM_OF_NUMBER, form_of_number as *const c_void, action) }
    }
}
