//! Weathers, climates and regions of the owner's plugins, as we and the game read them.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, fs, time::SystemTime};

use f4_formats::plugin::{self, Group, Item, Items, Tag};
use f4_forms::{
    Form, FormType, Forms,
    effect::Precipitation,
    form::FormId,
    global::Global,
    image::ImageSpace,
    light::GodRays,
    load_order::{Found, LoadOrder, Plugin},
    region::Region,
    sky::Climate,
    weather::Weather,
};
use f4_oracle::{
    data,
    game::Game,
    records::GameForm,
    shading::{Memory, nothing},
};

/// What the weather needs, with the same numbers in both.
pub struct Records {
    pub forms: Forms,
    pub originals: HashMap<FormId, GameForm>,
    /// Stand-ins for the sounds and objects of weathers, which only have a number.
    numbered: HashMap<FormId, Box<Memory>>,
}

/// Where a form has its number.
const NUMBER: usize = 0x14;

/// The types of records that are read. Weathers come before what has a list of them.
const TAGS: [Tag; 7] =
    [Weather::TAG, Global::TAG, Climate::TAG, Region::TAG, Precipitation::TAG, ImageSpace::TAG, GodRays::TAG];

/// Where a weather of the game has its links.
const PRECIPITATION: usize = 0xfb8;
const IMAGE_SPACES: usize = 0xdf8;
const SOUNDS: usize = 0xdc8;
const GOD_RAYS: usize = 0xe38;
/// An array of objects in the sky, with its size.
const OBJECTS: usize = 0xdd8;

impl Records {
    /// Reads the game and two add-ons.
    pub fn new(game: &mut Game) -> Self {
        const PLUGINS: [&str; 3] = ["Fallout4.esm", "DLCCoast.esm", "DLCNukaWorld.esm"];
        let contents = PLUGINS.map(|name| only_needed(&fs::read(data::folder().join(name)).unwrap()));
        let found = PLUGINS.iter().zip(&contents).map(|(&name, contents)| {
            let (header, _) = plugin::read(contents).unwrap();
            Found { name: name.into(), written: SystemTime::UNIX_EPOCH, header }
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        // SAFETY: the signature of `GetFormByNumericID`, and that of `RTDynamicCast` as far as it is read. What does nothing
        // loads a texture of colors, and changes a number in a record into one of this load order, which `let_find` does. Nothing else in this program needs any of them.
        unsafe {
            for address in [0x1427db200, 0x1401549f0] {
                game.replace(address, nothing as *const c_void);
            }
            game.replace(0x140152c90, find_form as *const c_void);
            game.replace(0x142936c62, same_object as *const c_void);
        }
        let mut records = Self { forms: Forms::default(), originals: HashMap::new(), numbered: HashMap::new() };
        for plugin in order.plugins() {
            let contents = &contents[PLUGINS.iter().position(|name| *name == plugin.name).unwrap()];
            records.forms.load(plugin, contents, None).unwrap();
            let mut new = Vec::new();
            for tag in TAGS {
                // Climates and regions look for their weathers at once.
                records.let_find(plugin);
                records.load(game, plugin::read(contents).unwrap().1, plugin, tag, &mut new);
            }
            for &(id, _) in new.iter().filter(|(_, tag)| *tag == Weather::TAG) {
                records.link(id, plugin);
            }
        }
        records
    }

    /// Lets the game read records of one type, and notes which ones these are.
    fn load(&mut self, game: &Game, items: Items<'_>, plugin: &Plugin, tag: Tag, new: &mut Vec<(FormId, Tag)>) {
        /// A region at the border of the world. The game would look for that world.
        const IS_BORDER: u32 = 0x40;
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == tag => {
                    let flags = if tag == Region::TAG { record.flags & !IS_BORDER } else { record.flags };
                    let form = game.load_form_with(tag, flags, record.version, &record.data().unwrap());
                    let id = plugin.form_id(record.id);
                    self.originals.insert(id, form);
                    new.push((id, tag));
                }
                Item::Record(_) => {}
                Item::Group(Group { items, .. }) => self.load(game, items, plugin, tag, new),
            }
        }
    }

    /// Lets the game find all forms that there are now, by the numbers that records of this plugin have for them.
    fn let_find(&self, plugin: &Plugin) {
        let found = self.originals.iter().flat_map(|(&id, form)| {
            let number = id.0 & 0xff_ffff;
            let numbers = (0..3).map(move |plugin| plugin << 24 | number);
            numbers.filter(move |&number| plugin.form_id(number) == id).map(|number| (number, form.address))
        });
        FOUND.set(found.collect());
    }

    /// The address of a form of the game, or 0 if there is none.
    pub fn address(&self, id: FormId) -> usize {
        self.originals.get(&id).map_or(0, |form| form.address)
    }

    /// The address of the stand-in for a sound or an object of a weather.
    pub fn address_of_numbered(&self, id: FormId) -> usize {
        self.numbered[&id].address()
    }

    /// The form that the game has at an address.
    pub fn id(&self, address: usize) -> Option<FormId> {
        self.originals.iter().find(|(_, form)| form.address == address).map(|(&id, _)| id)
    }

    /// Does what the game does with a weather after all plugins are read: it turns the numbers of forms into addresses.
    fn link(&mut self, id: FormId, plugin: &Plugin) {
        let form = self.address(id);
        // SAFETY: the numbers of forms are in these fields, and sounds are in a list whose items begin with such a number.
        unsafe {
            let mut list = (form + SOUNDS) as *const [*mut usize; 2];
            while !list.is_null() {
                let [sound, next] = *list;
                if !sound.is_null() && *sound != 0 {
                    let id = plugin.form_id(*sound as u32);
                    *sound = self.numbered.entry(id).or_insert_with(|| numbered(id)).address();
                }
                list = next.cast();
            }
            let (objects, count) = (*((form + OBJECTS) as *const *mut usize), *((form + OBJECTS + 0x10) as *const u32));
            for object in (0..count as usize).map(|place| objects.add(place)).filter(|&object| *object != 0) {
                let id = plugin.form_id(*object as u32);
                *object = self.numbered.entry(id).or_insert_with(|| numbered(id)).address();
            }
            let link = |place: *mut usize| {
                if *place != 0 {
                    *place = self.address(plugin.form_id(*place as u32));
                }
            };
            link((form + PRECIPITATION) as *mut usize);
            for time in 0..8 {
                link((form + IMAGE_SPACES + time * 8) as *mut usize);
                link((form + GOD_RAYS + time * 8) as *mut usize);
            }
        }
    }
}

/// A form of the game that only has its number.
fn numbered(id: FormId) -> Box<Memory> {
    let mut form = Memory::new();
    form.set(NUMBER, id.0);
    form
}

/// A plugin without the groups of other types, as reading all of it takes long.
fn only_needed(data: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let size = |place: usize| u32::from_le_bytes(data[place + 4..place + 8].try_into().unwrap()) as usize;
    // The size of a record is without its head, and that of a group with it.
    let mut place = HEAD + size(0);
    let mut kept = data[..place].to_vec();
    while place < data.len() {
        let group = &data[place..place + size(place)];
        if TAGS.iter().any(|tag| group[8..12] == tag.0) {
            kept.extend(group);
        }
        place += group.len();
    }
    kept
}

thread_local! {
    /// The forms that the game finds by their numbers.
    static FOUND: RefCell<HashMap<u32, usize>> = RefCell::default();
}

/// Stands for `TESForm::GetFormByNumericID`.
extern "win64" fn find_form(number: u32) -> usize {
    FOUND.with_borrow(|found| found.get(&number).copied().unwrap_or(0))
}

/// Stands for the check whether an object has a class. The tests only ask for forms that have the right one.
extern "win64" fn same_object(object: usize) -> usize {
    object
}

impl Records {
    /// All forms of a type that a test may use, in the order of their numbers.
    pub fn ids<T>(forms: std::slice::Iter<'_, Form<T>>) -> Vec<FormId> {
        let mut ids: Vec<_> = forms.filter(|form| !form.is_deleted()).map(|form| form.id).collect();
        ids.sort_by_key(|id| id.0);
        ids
    }
}
