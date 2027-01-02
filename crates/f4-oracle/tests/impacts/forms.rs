//! The owner's impacts, sets, materials and footsteps, as we read them and as the game does.

use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_formats::plugin::{self, Item, Items, Tag};
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder, Plugin},
};
use f4_oracle::{data, game::Game, records::GameForm};

use crate::replace_all;

/// The types that are loaded, in an order in which links go to earlier ones.
const TYPES: [Tag; 7] =
    [Tag(*b"EFSH"), Tag(*b"TXST"), Tag(*b"MATT"), Tag(*b"IPCT"), Tag(*b"IPDS"), Tag(*b"FSTP"), Tag(*b"FSTS")];

/// Forms of the owner, twice.
pub struct Both {
    /// Ours.
    pub ours: Forms,
    /// Where the game has each of its forms.
    pub theirs: HashMap<FormId, usize>,
    names: HashMap<usize, FormId>,
}

/// The plugin that is read, and the forms of the game so far.
#[derive(Default)]
struct Loading {
    plugin: Option<Plugin>,
    forms: HashMap<FormId, usize>,
}

static LOADING: LazyLock<Mutex<Loading>> = LazyLock::new(Mutex::default);

fn loading() -> MutexGuard<'static, Loading> {
    LOADING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stands for `TESForm::GetFormByNumericID`.
unsafe extern "win64" fn form_with_number(number: u32) -> usize {
    loading().forms.get(&FormId(number)).copied().unwrap_or(0)
}

/// Stands for `TESForm::AddCompileIndex`, which turns a number of a plugin into one of the running game.
unsafe extern "win64" fn number_in_game(number: *mut u32, _: usize) {
    if let Some(plugin) = &loading().plugin {
        // SAFETY: the game gives the place of a number.
        unsafe { *number = plugin.form_id(*number).0 };
    }
}

/// Stands for `BGSAudio::GetSoundDescriptor`. Nothing asks the sound anything, so its number stands for it.
unsafe extern "win64" fn sound_with_number(number: u32) -> usize {
    number as usize
}

/// Stands for `BSTextureDB::GetDBID`: no texture is there.
unsafe extern "win64" fn has_no_texture(_: usize, _: usize) -> bool {
    false
}

type Records = HashMap<Tag, Vec<(u32, u16, u32, Vec<u8>)>>;

fn collect(items: Items<'_>, records: &mut Records) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if TYPES.contains(&record.tag) => {
                let data = record.data().unwrap().into_owned();
                records.entry(record.tag).or_default().push((record.id, record.version, record.flags, data));
            }
            Item::Record(_) => {}
            Item::Group(group) => collect(group.items, records),
        }
    }
}

impl Both {
    /// The forms, which are loaded once for all tests.
    pub fn get(game: &mut Game) -> &'static Self {
        static BOTH: Mutex<Option<&'static Both>> = Mutex::new(None);
        BOTH.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| Box::leak(Box::new(Self::load(game))))
    }

    /// The number of a form of the game.
    pub fn id_of(&self, address: usize) -> Option<FormId> {
        self.names.get(&address).copied()
    }

    /// Where the game has a form, or 0.
    pub fn their<T>(&self, link: Option<Link<T>>) -> usize {
        link.and_then(|link| self.theirs.get(&link.id)).copied().unwrap_or(0)
    }

    fn load(game: &mut Game) -> Self {
        // SAFETY: these have the signatures of the functions that they stand for.
        unsafe {
            replace_all(
                game,
                &[
                    (0x1_4015_2c90, form_with_number as *const c_void),
                    (0x1_4015_49f0, number_in_game as *const c_void),
                    (0x1_4082_f6b0, sound_with_number as *const c_void),
                    (0x1_41c9_6fb0, has_no_texture as *const c_void),
                ],
            );
        }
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
        let mut ours = Forms::default();
        for plugin in order.plugins() {
            ours.load(plugin, &contents[&plugin.name], None).unwrap();
            read(game, plugin, &contents[&plugin.name]);
        }
        let mut loading = loading();
        // What the tests do later has the numbers of the running game.
        loading.plugin = None;
        let theirs = loading.forms.clone();
        drop(loading);
        inherit(game, &ours, &theirs);
        let names = theirs.iter().map(|(&id, &address)| (address, id)).collect();
        Self { ours, theirs, names }
    }
}

/// Lets the game read a plugin.
fn read(game: &Game, plugin: &Plugin, data: &[u8]) {
    loading().plugin = Some(plugin.clone());
    let mut records = Records::new();
    collect(plugin::read(data).unwrap().1, &mut records);
    let mut forms = Vec::new();
    for tag in TYPES {
        for (number, version, flags, data) in records.remove(&tag).unwrap_or_default() {
            let id = plugin.form_id(number);
            let old = loading().forms.get(&id).copied();
            let form = match old {
                Some(address) => {
                    let form = GameForm { address };
                    game.load_form_again(&form, tag, version, &data);
                    form
                }
                None => game.load_form_with(tag, flags, version, &data),
            };
            loading().forms.insert(id, form.address);
            forms.push((tag, form));
        }
    }
    // The sets wait for the materials of all plugins.
    for (tag, form) in &forms {
        const FLAGS: usize = 0x10;
        const IS_READY: u32 = 1 << 3;
        // `InitItemImpl` of each class.
        let find_links = match &tag.0 {
            b"MATT" => 0x1_404b_33a0,
            b"IPCT" => 0x1_404a_bee0,
            b"FSTP" => 0x1_404a_a330,
            b"FSTS" => 0x1_404a_ac10,
            _ => continue,
        };
        // SAFETY: all forms have their flags there, and the signature is that of the original.
        unsafe {
            *((form.address + FLAGS) as *mut u32) &= !IS_READY;
            game.function::<unsafe extern "win64" fn(usize)>(find_links)(form.address);
        }
    }
}

/// Lets the game add to each set what its materials have from their parents, as it does once all is read.
fn inherit(game: &Game, ours: &Forms, theirs: &HashMap<FormId, usize>) {
    const ADD_INHERITED: usize = 0x1_404a_ec70;
    const MAP: usize = 0x28;
    for set in &ours.impact_sets {
        let map = theirs[&set.id] + MAP;
        for material in &ours.material_types {
            // SAFETY: the signature of the function that goes through all materials for a set.
            unsafe {
                game.function::<unsafe extern "win64" fn(*const usize, usize)>(ADD_INHERITED)(
                    &raw const map,
                    theirs[&material.id],
                );
            }
        }
    }
}
