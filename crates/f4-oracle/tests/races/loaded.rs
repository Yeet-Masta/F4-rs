//! The races of the owner's plugins with what belongs to them, in the game and in the port.
//!
//! The game reads the records itself, finds the forms that they link to, and does with each form what it does after
//! reading. Only what needs more than forms is cut off: animations, and files with the bones of faces. A made-up plugin
//! at the end has what the owner's do not.

use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{Mutex, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, GroupKind, Header, Item, Record, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    body::BodyParts,
    combat::EquipSlot,
    head::HeadPart,
    list::DefaultObjects,
    load_order::{Found, LoadOrder, Plugin, Slot},
    movement::MovementType,
    race::Race,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

use crate::made_up;

/// What both sides read. For all other types, the game only has empty forms, so that links find them.
const READ: [Tag; 7] =
    [Race::TAG, EquipSlot::TAG, MovementType::TAG, BodyParts::TAG, ActorValue::TAG, HeadPart::TAG, DefaultObjects::TAG];

/// Where the game keeps the default movement types in its list of default objects.
const MOVEMENTS: [usize; 4] = [0x6e8, 0x6f0, 0x6f8, 0x700];

/// The forms of both sides.
pub struct Loaded {
    pub forms: Forms,
    addresses: HashMap<FormId, usize>,
    ids: HashMap<usize, FormId>,
    types: HashMap<FormId, Tag>,
}

/// Where a form of the game is, and the plugin that had its last record.
#[derive(Clone, Copy)]
struct Place {
    address: usize,
    plugin: usize,
}

/// What the game's own functions look forms up in while they link them.
struct Index {
    plugins: Vec<Plugin>,
    places: HashMap<FormId, Place>,
}

static INDEX: Mutex<Option<Index>> = Mutex::new(None);

impl Loaded {
    /// The game's form with this number.
    pub fn theirs(&self, id: FormId) -> GameForm {
        GameForm { address: self.addresses[&id] }
    }

    /// The address of the game's form, or 0.
    pub fn address(&self, id: FormId) -> usize {
        self.addresses.get(&id).copied().unwrap_or(0)
    }

    /// The address of the form that a link leads to, or 0 if that does not exist or has another type.
    pub fn target<T: FormType>(&self, link: Option<Link<T>>) -> usize {
        let id = link.map(|link| link.id).filter(|id| self.types.get(id) == Some(&T::TAG));
        id.map_or(0, |id| self.address(id))
    }

    /// The number of the form at this address. Nothing for 0.
    pub fn id(&self, address: usize) -> Option<FormId> {
        (address != 0).then(|| self.ids[&address])
    }
}

/// The forms, read once.
pub fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(load)
}

/// The groups of a plugin with records that either side needs.
fn is_wanted(tag: Tag) -> bool {
    !matches!(&tag.0, b"CELL" | b"WRLD" | b"DIAL" | b"NAVI" | b"REGN" | b"LAND" | b"SCEN")
}

/// The owner's plugins in their order with their contents, and the made-up one.
fn plugins() -> Vec<(Plugin, Vec<u8>)> {
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut all: Vec<_> =
        order.plugins().iter().map(|plugin| (plugin.clone(), contents.remove(&plugin.name).unwrap())).collect();
    let slot = Slot::Normal(u8::try_from(all.len()).unwrap());
    let masters = all.iter().map(|(plugin, _)| plugin.slot).collect();
    let made_up = Plugin { name: "Made up".to_owned(), header: Header::default(), slot, masters };
    let contents = made_up::contents(&all, &mut Random::new(5));
    all.push((made_up, contents));
    all
}

/// The records of the wanted groups, without those that only change a part.
fn records(contents: &[u8]) -> Vec<Record<'_>> {
    const PARTIAL: u32 = 0x4000;

    let mut records = Vec::new();
    for item in plugin::read(contents).unwrap().1 {
        match item.unwrap() {
            Item::Record(record) => records.push(record),
            Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if is_wanted(tag)) => {
                for item in group.items {
                    match item.unwrap() {
                        Item::Record(record) if record.flags & PARTIAL == 0 => records.push(record),
                        // What quests say is in groups of its own.
                        Item::Record(_) | Item::Group(_) => {}
                    }
                }
            }
            Item::Group(_) => {}
        }
    }
    records
}

/// A record as it is in a file, so that the port reads it.
fn write(record: &Record<'_>) -> Vec<u8> {
    const IS_PACKED: u32 = 0x4_0000;

    let data = record.data().unwrap();
    let head = [data.len() as u32, record.flags & !IS_PACKED, record.id, 0, record.version.into()];
    [&record.tag.0[..], head.map(u32::to_le_bytes).as_flattened(), &data].concat()
}

/// Cuts off what needs more than forms.
fn cut_off(game: &mut Game) {
    extern "win64" fn nothing() -> usize {
        0
    }
    // Places for animations, and the files with the bones of faces.
    let functions = [
        0x1_4060_7ff0,
        0x1_4003_0600,
        0x1_4003_0420,
        0x1_4003_01e0,
        // `BGSAnimationSubGraphDataSingleton::GetMatchedSubGraphData`, `TESRace::ReadFacialBoneRegions`.
        0x1_4003_07b0,
        0x1_4060_5ad0,
        // `TESDataHandler::AddFormToDataHandler`, for the body of the player that the game makes up.
        0x1_4010_e850,
    ];
    for address in functions {
        // SAFETY: none of these has to give anything, and 0 is "no" for those that say whether there is something.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
}

/// Lets the game find forms by the numbers in their records.
fn link(game: &mut Game) {
    extern "win64" fn file_of(form: usize, _: i32) -> usize {
        let index = INDEX.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: all forms have their own number there, which `load` has set.
        let id = FormId(unsafe { ((form + 0x14) as *const u32).read() });
        // Not 0, which would mean that there is none.
        index.as_ref().unwrap().places[&id].plugin + 1
    }
    extern "win64" fn to_running_game(id: &mut u32, file: usize) {
        let index = INDEX.lock().unwrap_or_else(PoisonError::into_inner);
        if *id != 0 {
            *id = index.as_ref().unwrap().plugins[file - 1].form_id(*id).0;
        }
    }
    extern "win64" fn form_of(id: u32) -> usize {
        let index = INDEX.lock().unwrap_or_else(PoisonError::into_inner);
        index.as_ref().unwrap().places.get(&FormId(id)).map_or(0, |place| place.address)
    }
    // `TESForm::GetFile`, `AddCompileIndex` and `GetFormByNumericID`.
    let functions = [
        (0x1_4015_3690, file_of as *const c_void),
        (0x1_4015_49f0, to_running_game as *const c_void),
        (0x1_4015_2c90, form_of as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, function) };
    }
}

fn load() -> Loaded {
    let plugins = plugins();
    let mut forms = Forms::default();
    for (plugin, contents) in &plugins {
        let kept = records(contents).iter().filter(|record| READ.contains(&record.tag)).map(write).collect::<Vec<_>>();
        let header = [&b"TES4"[..], &[0; 20]].concat();
        forms.load(plugin, &[header, kept.concat()].concat(), None).unwrap();
    }

    let mut game = game();
    cut_off(&mut game);
    let mut places: HashMap<FormId, Place> = HashMap::new();
    let mut types = HashMap::new();
    for value in game.actor_values() {
        // SAFETY: all forms have their number there.
        let id = FormId(unsafe { value.get(0x14) });
        places.insert(id, Place { address: value.address, plugin: 0 });
        types.insert(id, ActorValue::TAG);
    }
    let objects = game.create_form(DefaultObjects::TAG).unwrap();
    let mut movements = [0_u32; 4];
    let mut default_movements = [FormId(0); 4];
    for (index, (plugin, contents)) in plugins.iter().enumerate() {
        for record in records(contents) {
            let (id, data) = (plugin.form_id(record.id), record.data().unwrap());
            if record.tag == DefaultObjects::TAG {
                game.load_form_again(&objects, record.tag, record.version, &data);
                // SAFETY: the places have links, which are still numbers.
                let now = MOVEMENTS.map(|place| unsafe { objects.get::<u32>(place) });
                for place in 0..MOVEMENTS.len() {
                    if now[place] != movements[place] {
                        default_movements[place] = plugin.form_id(now[place]);
                    }
                }
                movements = now;
                continue;
            }
            let address = match places.get(&id) {
                Some(old) => {
                    if READ.contains(&record.tag) {
                        game.load_form_again(&GameForm { address: old.address }, record.tag, record.version, &data);
                    }
                    old.address
                }
                None if READ.contains(&record.tag) => {
                    game.load_form_with(record.tag, record.flags, record.version, &data).address
                }
                None => match game.create_form(record.tag) {
                    Some(form) => form.address,
                    None => continue,
                },
            };
            // SAFETY: as above.
            unsafe { ((address + 0x14) as *mut u32).write(id.0) };
            places.insert(id, Place { address, plugin: index });
            types.insert(id, record.tag);
        }
    }

    let addresses = places.iter().map(|(id, place)| (*id, place.address)).collect::<HashMap<_, _>>();
    let plugins = plugins.into_iter().map(|(plugin, _)| plugin).collect();
    *INDEX.lock().unwrap_or_else(PoisonError::into_inner) = Some(Index { plugins, places });
    link(&mut game);
    finish(&game, &forms, &addresses);
    // SAFETY: the signature is that of the original, which gives its list of default objects.
    unsafe {
        let list = game.function::<unsafe extern "win64" fn() -> usize>(0x1_4006_b2a0)();
        for (place, id) in MOVEMENTS.into_iter().zip(default_movements) {
            ((list + place) as *mut usize).write(addresses[&id]);
        }
    }
    let ids = addresses.iter().map(|(id, address)| (*address, *id)).collect();
    Loaded { forms, addresses, ids, types }
}

/// Lets the game do what it does with forms after it has read all plugins.
fn finish(game: &Game, forms: &Forms, addresses: &HashMap<FormId, usize>) {
    type Finish = unsafe extern "win64" fn(usize);

    let finish = |function: usize, ids: Vec<FormId>| {
        for id in ids {
            // SAFETY: the signature is that of `InitItemImpl`, and the form is of its class.
            unsafe { game.function::<Finish>(function)(addresses[&id]) };
        }
    };
    finish(0x1_4056_3f60, forms.equip_slots.iter().map(|form| form.id).collect());
    finish(0x1_4056_cc20, forms.movement_types.iter().map(|form| form.id).collect());
    finish(0x1_4055_f510, forms.body_parts.iter().map(|form| form.id).collect());
    finish(0x1_4060_09e0, forms.races.iter().map(|form| form.id).collect());
    // SAFETY: the signature is that of `GenerateDefaultBodyPartData`, which has no arguments.
    unsafe { game.function::<unsafe extern "win64" fn()>(0x1_4055_f7a0)() };
}
