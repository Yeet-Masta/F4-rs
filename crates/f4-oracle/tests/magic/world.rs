//! The same plugins here and in the game, as far as magic goes.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::{CStr, c_char, c_void},
    fs, ptr,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use f4_formats::{
    archive::Archive,
    plugin::{self, Fields, Header, Item, Items, Record, Tag},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    Form, FormId, FormType, Forms,
    actor_value::ActorValue,
    combat::DamageType,
    explosion::{Explosion, Hazard},
    global::Global,
    keyword::Keyword,
    light::Light,
    load_order::{Found, LoadOrder, Plugin},
    magic::{Enchantment, Ingestible, Ingredient, MagicEffect, Spell},
    perk::Perk,
    projectile::Projectile,
    record::Texts,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

use crate::made_up;

/// The types of records that magic needs, in an order in which each only needs those before it.
const TYPES: [Tag; 14] = [
    ActorValue::TAG,
    Keyword::TAG,
    Global::TAG,
    DamageType::TAG,
    Projectile::TAG,
    Explosion::TAG,
    Light::TAG,
    Hazard::TAG,
    MagicEffect::TAG,
    Spell::TAG,
    Enchantment::TAG,
    Ingestible::TAG,
    Ingredient::TAG,
    Perk::TAG,
];

/// Plugins that both have read.
pub struct World {
    pub forms: Forms,
    /// Where the game has each form.
    theirs: BTreeMap<FormId, usize>,
    /// The global variables of the game by their names in small letters.
    globals: HashMap<String, usize>,
}

/// Where forms have their number.
const ID: usize = 0x14;

/// What the game finds while it reads a plugin.
#[derive(Default)]
struct Lookup {
    plugin: Option<Plugin>,
    forms: BTreeMap<FormId, usize>,
    /// Labels for numbers that are not known.
    others: BTreeMap<FormId, usize>,
    globals: HashMap<String, usize>,
    /// The functions of labels.
    functions: usize,
}

static LOOKUP: LazyLock<Mutex<Lookup>> = LazyLock::new(Mutex::default);

fn lookup() -> MutexGuard<'static, Lookup> {
    LOOKUP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stands in for `TESForm::AddCompileIndex`, which turns a number of a plugin into that of the running game.
extern "win64" fn number_in_game(id: &mut u32, _file: usize) {
    if let Some(plugin) = &lookup().plugin {
        *id = plugin.form_id(*id).0;
    }
}

/// Stands in for `TESForm::GetFormByNumericID`. Conditions need more forms than magic does, and the game compares
/// these. So each number that is not known gets a label with this number, which is not used for anything else.
extern "win64" fn form_by_number(id: u32) -> usize {
    const SIZE: usize = 0x200;
    let lookup = &mut *lookup();
    if id == 0 || lookup.functions == 0 || lookup.plugin.is_none() {
        return lookup.forms.get(&FormId(id)).copied().unwrap_or(0);
    }
    let known = lookup.forms.get(&FormId(id)).or_else(|| lookup.others.get(&FormId(id)));
    known.copied().unwrap_or_else(|| {
        let mut label = vec![0_usize; SIZE / 8];
        label[0] = lookup.functions;
        // The number is at 0x14, and the type at 0x1a.
        label[2] = (id as usize) << 32;
        label[3] = 4 << 16;
        let address = label.leak().as_ptr().expose_provenance();
        lookup.others.insert(FormId(id), address);
        address
    })
}

/// Stands in for the function that finds a form by its name.
unsafe extern "win64" fn form_by_name(name: *const c_char) -> usize {
    if name.is_null() {
        return 0;
    }
    // SAFETY: the game passes text that ends with a zero.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().to_ascii_lowercase();
    lookup().globals.get(&name).copied().unwrap_or(0)
}

/// Stands in for `TESDataHandler::AddFormToDataHandler`, which gets the effect that the game itself makes.
extern "win64" fn add_form(_handler: usize, form: usize) {
    // SAFETY: the game passes a form, which has its number there.
    let id = unsafe { GameForm { address: form }.get(ID) };
    lookup().forms.insert(FormId(id), form);
}

/// The address of the function at this offset of an object's table.
pub fn virtual_function(object: usize, offset: usize) -> usize {
    // SAFETY: all forms begin with a pointer to such a table.
    unsafe { *((*(object as *const usize) + offset) as *const usize) }
}

/// The last record of each form, with its plugin.
type Records<'a> = BTreeMap<FormId, (&'a Plugin, Record<'a>)>;

fn find_records<'a>(items: Items<'a>, plugin: &'a Plugin, records: &mut Records<'a>) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if TYPES.contains(&record.tag) => {
                let id = plugin.form_id(record.id);
                // What a plugin takes out of the game stays as it was.
                if record.flags & Record::DELETED == 0 || !records.contains_key(&id) {
                    records.insert(id, (plugin, record));
                }
            }
            Item::Record(_) => {}
            Item::Group(group) => find_records(group.items, plugin, records),
        }
    }
}

/// A plugin without the groups of records that magic does not need.
fn without_others(data: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut kept = data[..HEAD + number(4)].to_vec();
    let mut at = kept.len();
    while at < data.len() {
        let group = &data[at..at + number(at + 4)];
        if TYPES.iter().any(|tag| tag.0 == group[8..12]) {
            kept.extend(group);
        }
        at += group.len();
    }
    kept
}

/// The texts of `Fallout4.esm`.
fn texts() -> Texts {
    let archive = Archive::open(data::folder().join("Fallout4 - Interface.ba2")).unwrap();
    let table = |extension: &str, ends| {
        let path = format!("strings/fallout4_en.{extension}");
        let has_path = |found: &str| found.replace('\\', "/").eq_ignore_ascii_case(&path);
        let entry = archive.entries().iter().find(|entry| has_path(data::path_of(entry))).unwrap();
        StringTable::read(&archive.read(entry).unwrap(), ends).unwrap()
    };
    Texts {
        names: table("strings", TextEnds::Zero),
        descriptions: table("dlstrings", TextEnds::Size),
        speech: table("ilstrings", TextEnds::Size),
    }
}

impl World {
    /// The owner's plugins, whose texts are only numbers.
    pub fn real() -> &'static Self {
        static WORLD: LazyLock<World> = LazyLock::new(|| {
            let read = |path: std::path::PathBuf| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, without_others(&fs::read(path).unwrap()))
            };
            World::new(data::files("esm").into_iter().map(read).collect(), None)
        });
        &WORLD
    }

    /// `Fallout4.esm` with its texts.
    pub fn with_texts() -> Self {
        let name = "Fallout4.esm";
        let data = without_others(&fs::read(data::folder().join(name)).unwrap());
        Self::new(vec![(name.into(), data)], Some(&texts()))
    }

    /// Magic that is made up.
    pub fn made_up() -> &'static Self {
        static WORLD: LazyLock<World> =
            LazyLock::new(|| World::new(vec![("MadeUp.esm".into(), made_up::plugin())], None));
        &WORLD
    }

    fn new(contents: Vec<(String, Vec<u8>)>, texts: Option<&Texts>) -> Self {
        let found = contents.iter().map(|(name, data)| {
            let header: Header = plugin::read(data).unwrap().0;
            Found { name: name.clone(), written: SystemTime::UNIX_EPOCH, header }
        });
        let chosen: String = contents.iter().map(|(name, _)| format!("*{name}\n")).collect();
        let order = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
        assert_eq!(order.plugins().len(), contents.len());

        let mut forms = Forms::default();
        let mut records = Records::new();
        for plugin in order.plugins() {
            let (_, data) = contents.iter().find(|(name, _)| *name == plugin.name).unwrap();
            forms.load(plugin, data, texts).unwrap();
            find_records(plugin::read(data).unwrap().1, plugin, &mut records);
        }
        let (theirs, globals) = load_into_game(&mut game(), &records, &forms, texts.is_some());
        Self { forms, theirs, globals }
    }

    /// Where the game has this form.
    pub fn theirs<T>(&self, form: &Form<T>) -> usize {
        self.theirs[&form.id]
    }

    /// Has the game, which finds the forms of this world.
    pub fn game(&self) -> MutexGuard<'static, Game> {
        let game = game();
        *lookup() = Lookup { forms: self.theirs.clone(), globals: self.globals.clone(), ..Lookup::default() };
        game
    }
}

/// Lets the game read records and look for what they refer to. Gives the addresses of all forms, and of the global
/// variables by their names.
fn load_into_game(
    game: &mut Game,
    records: &Records<'_>,
    ours: &Forms,
    has_texts: bool,
) -> (BTreeMap<FormId, usize>, HashMap<String, usize>) {
    /// Where the table of a form has the function that looks for what it refers to.
    const INITIALIZE: usize = 0xb0;
    const MAKE_EFFECTS: usize = 0x1_4007_2bc0;

    // SAFETY: the signatures are those of the original. Tests of this program never need the original ones.
    unsafe {
        game.replace(0x1_4015_49f0, number_in_game as *const c_void);
        game.replace(0x1_4015_2c90, form_by_number as *const c_void);
        game.replace(0x1_4015_2eb0, form_by_name as *const c_void);
        game.replace(0x1_4010_e850, add_form as *const c_void);
    }
    // SAFETY: all forms have their number there.
    let id = |form: &GameForm| FormId(unsafe { form.get(ID) });
    let built_in = game.actor_values().into_iter().map(|form| (id(&form), form.address)).collect();
    let label = game.create_form(Keyword::TAG).unwrap();
    // SAFETY: all forms begin with the address of their functions.
    let functions = unsafe { label.get(0) };
    *lookup() = Lookup { forms: built_in, functions, ..Lookup::default() };
    // SAFETY: the signature of `EffectSettingCollection::CreateDefaultEffects`.
    unsafe { game.function::<unsafe extern "win64" fn()>(MAKE_EFFECTS)() };
    for tag in TYPES {
        for (&id, (plugin, record)) in records.iter().filter(|(_, (_, record))| record.tag == tag) {
            let existing = lookup().forms.get(&id).copied();
            if tag == ActorValue::TAG && existing.is_some() {
                // The game's own actor values stay as they are. Nothing that matters here differs.
                let unchanged = Forms::default();
                let [before, after] = [&unchanged, ours].map(|forms| &forms.actor_values.get(id).unwrap().data);
                assert_eq!((before.kind, before.flags), (after.kind, after.flags), "{id}");
                continue;
            }
            lookup().plugin = Some((*plugin).clone());
            let description = ours.magic_effects.get(id).and_then(|effect| effect.data.description.as_deref());
            let data = fields_for_game(&record.data().unwrap(), description.filter(|_| has_texts));
            let form = match existing.map(|address| GameForm { address }) {
                Some(form) => {
                    game.load_form_again(&form, tag, record.version, &data);
                    form
                }
                None => game.load_form_with(tag, record.flags & !Record::COMPRESSED, record.version, &data),
            };
            // SAFETY: all forms have their number there, and the function is that of the form's class.
            unsafe {
                ((form.address + ID) as *mut u32).write(id.0);
                let initialize = virtual_function(form.address, INITIALIZE);
                game.function::<unsafe extern "win64" fn(usize)>(initialize)(form.address);
            }
            lookup().forms.insert(id, form.address);
            if tag == Global::TAG
                && let Some(name) = ours.globals.get(id).unwrap().name
            {
                lookup().globals.insert(name.to_ascii_lowercase(), form.address);
            }
        }
    }
    let found = std::mem::take(&mut *lookup());
    (found.forms, found.globals)
}

/// The fields of a record without its scripts, as the machine that runs them is not there. The description of an effect
/// can be given as text, where the field only has the number of one.
fn fields_for_game(data: &[u8], description: Option<&str>) -> Vec<u8> {
    let fields = Fields::new(data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
    fields
        .flat_map(|part| match (&part.tag.0, description) {
            (b"DNAM", Some(text)) => made_up::text(&part.tag.0, text),
            _ => made_up::field(&part.tag.0, part.data),
        })
        .collect()
}

/// A text that the game is to write to: a `BSString` without letters.
#[repr(C)]
pub struct GameText {
    letters: *const c_char,
    lengths: u64,
}

impl GameText {
    pub const fn new() -> Self {
        Self { letters: ptr::null(), lengths: 0 }
    }

    /// What the game wrote.
    pub fn read(&self) -> String {
        if self.letters.is_null() {
            return String::new();
        }
        // SAFETY: the game puts a pointer to its text there, which ends with a zero.
        unsafe { CStr::from_ptr(self.letters) }.to_str().unwrap().to_owned()
    }
}
