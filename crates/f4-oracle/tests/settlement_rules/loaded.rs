//! The owner's recipes with everything that they make and take, as the port and the game have them.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::name::Name;
use f4_formats::plugin::{self, Fields, Group, GroupKind, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    component::Component,
    condition::Condition,
    effect::Spline,
    global::Global,
    item::MiscItem,
    keyword::Keyword,
    light::Light,
    list::{DefaultObject, FormList},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin},
    part::{Part, Recipe},
};
use f4_gameplay::{
    crafting::{BenchForms, Catalog},
    settlement::recipes::{RecipeLabels, Recipes},
};
use f4_oracle::{data, game::Game};

use crate::{
    original::{Object, call, read, room, world, write},
    stage,
};

/// The types of records that the game reads for these tests, in this order.
const READ: [Tag; 8] =
    [Keyword::TAG, Global::TAG, Component::TAG, MiscItem::TAG, Light::TAG, FormList::TAG, Part::TAG, Recipe::TAG];

/// The types of records that are there without what is in them.
const KEPT: [Tag; 2] = [DefaultObject::TAG, Spline::TAG];

/// Where the game has the forms that it knows by these names.
const NAMED: [(&str, usize); 5] = [
    ("WorkshopScrappableKeyword", 0x1_458d_fab8),
    ("WorkshopAlwaysShowIcon", 0x1_458d_f7c8),
    ("WorkbenchScrappableKeyword", 0x1_459d_c868),
    ("WorkshopItem", 0x1_458d_ff40),
    ("WorkshopNoScrapKeyword_DO", 0x1_458d_fb28),
];

/// Where the game has the object with all forms.
const ALL_FORMS: usize = 0x1_458c_f080;
/// The player. Only its address matters here.
const PLAYER: usize = 0x1_45aa_4388;
const PLAYER_SIZE: usize = 0x1000;

/// The forms of both sides.
pub struct Loaded {
    pub forms: Forms,
    /// The addresses of the forms in the game, by number.
    addresses: BTreeMap<u32, Object>,
    /// The game's object with all forms, of which it has the recipes.
    all: Object,
}

/// A record with the number that it has in the game.
struct Raw {
    tag: Tag,
    id: FormId,
    /// The number that it has in its plugin.
    local: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
    /// The plugin that it is from.
    plugin: usize,
}

/// What the stand-ins for functions of the game know while it loads.
#[derive(Default)]
struct Loading {
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<u32, Vec<Object>>,
    /// Where all forms are.
    addresses: BTreeSet<Object>,
    /// The plugin of the record that the game reads or links.
    plugin: Option<Plugin>,
}

fn loading() -> MutexGuard<'static, Loading> {
    static LOADING: Mutex<Loading> =
        Mutex::new(Loading { labels: BTreeMap::new(), addresses: BTreeSet::new(), plugin: None });
    LOADING.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
    /// The numbers of built-in forms.
    const BUILT_IN: u32 = 0x7ff;
    if let Some(plugin) = loading().plugin.as_ref().filter(|_| *number > BUILT_IN) {
        *number = plugin.form_id(*number).0;
    }
}

extern "win64" fn to_number_of_file(file: usize, number: &mut u32) {
    to_running_number(number, file);
}

extern "win64" fn place_of_label(label: Object, kind: u32) -> u16 {
    let loading = loading();
    let place = loading.labels.get(&kind).and_then(|labels| labels.iter().position(|other| *other == label));
    place.map_or(u16::MAX, |place| place.try_into().unwrap())
}

extern "win64" fn label_at(kind: u32, place: u16) -> Object {
    loading().labels.get(&kind).and_then(|labels| labels.get(usize::from(place)).copied()).unwrap_or(0)
}

/// Stands for functions that say no or nothing.
pub extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn is_true(condition: Object, _asked: Object) -> bool {
    let parameter: Object = read(condition, 0x20);
    // The parameter is a form, or a number that is no address.
    let parameter = if loading().addresses.contains(&parameter) { FormId(read(parameter, 0x14)) } else { FormId(0) };
    answer(read(condition, 0x18), parameter)
}

/// How conditions are answered here. It differs for the seed.
static SEED: Mutex<u32> = Mutex::new(0);

pub fn set_seed(seed: u32) {
    *SEED.lock().unwrap_or_else(PoisonError::into_inner) = seed;
}

fn answer(function: u16, parameter: FormId) -> bool {
    let seed = *SEED.lock().unwrap_or_else(PoisonError::into_inner);
    let number = (u32::from(function) << 16 ^ parameter.0 ^ seed).wrapping_mul(0x9e37_79b1);
    number >> 30 != 0
}

/// Whether a condition is true in these tests: the same as the game is told.
pub fn judge(condition: &Condition) -> bool {
    let parameter = condition.parameters[0].form;
    answer(condition.function, if world().forms.contains_key(&parameter.0) { parameter } else { FormId(0) })
}

/// Lets a `BSTArray` of the game have these items.
pub fn write_array<T>(array: Object, items: Vec<T>) {
    write(array, 8, items.len() as u32);
    write(array, 0x10, items.len() as u32);
    write(array, 0, items.leak().as_ptr().expose_provenance());
}

/// The game with all forms of [`Loaded`]. Stand-ins take the place of plugins and conditions.
pub fn with_forms(action: impl FnOnce(&Loaded, &mut Game)) {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    let functions: [(usize, *const c_void); 6] = [
        // `TESForm::AddCompileIndex`, `TESFile::GetIndexFile` and `AdjustFormIDFileIndex`.
        (0x1_4015_49f0, to_running_number as *const c_void),
        (0x1_4012_f980, nothing as *const c_void),
        (0x1_4013_1fa0, to_number_of_file as *const c_void),
        // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
        (0x1_4056_8ff0, place_of_label as *const c_void),
        (0x1_4056_9070, label_at as *const c_void),
        // `TESConditionItem::IsTrue`.
        (0x1_4072_c530, is_true as *const c_void),
    ];
    // This forgets all forms of the test before.
    let mut game = stage::alone();
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    let loaded = LOADED.get_or_init(|| Loaded::new(&game));
    world().forms.extend(&loaded.addresses);
    // The names of forms that `alone` made up mean those of the owner here.
    for (name, place) in NAMED {
        write(place, 0, loaded.address(named(&loaded.forms, name).expect("a default object")));
    }
    loaded.show();
    write(PLAYER, 0, room(PLAYER_SIZE));
    // `Workshop::InitItemRecipeMaps`.
    call!(game, 0x1_4021_26e0, fn());
    action(loaded, &mut game);
    write(ALL_FORMS, 0, 0_usize);
    write(PLAYER, 0, 0_usize);
}

/// The form that a default object of the owner's plugins names.
fn named(forms: &Forms, name: &str) -> Option<FormId> {
    Some(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?.id)
}

impl Loaded {
    fn new(game: &Game) -> Self {
        /// The function that links a form, and the place of the array of recipes among all forms.
        const LINK_FORM: usize = 0x1_4015_2bc0;
        const RECIPES: usize = 0xdd0;
        const ALL_FORMS_SIZE: usize = 0x1020;

        let (plugins, records) = records();
        let mut forms = Forms::default();
        for (place, plugin) in plugins.iter().enumerate() {
            let of_plugin = records.iter().filter(|record| record.plugin == place);
            forms.load(plugin, &contents(of_plugin), None).unwrap();
        }
        // The last record of each form counts. The game looks for some forms while it reads others.
        let mut last: BTreeMap<FormId, &Raw> = BTreeMap::new();
        for record in &records {
            last.insert(record.id, record);
        }
        let order_of = |tag: Tag| READ.iter().position(|other| *other == tag);
        let mut order: Vec<_> = last.values().filter(|record| order_of(record.tag).is_some()).collect();
        order.sort_by_key(|record| (order_of(record.tag), record.id));

        let mut addresses = BTreeMap::new();
        let mut add = |id: FormId, form: Object| {
            write(form, 0x14, id.0);
            addresses.insert(id.0, form);
            loading().addresses.insert(form);
            world().forms.insert(id.0, form);
        };
        for record in &order {
            loading().plugin = Some(plugins[record.plugin].clone());
            let form = game.load_form_with(record.tag, record.flags, record.version, &record.data).address;
            const IS_TEMPORARY: u32 = 0x4000;
            write(form, 0x10, read::<u32>(form, 0x10) & !IS_TEMPORARY);
            add(record.id, form);
            if let Some(keyword) = forms.keywords.get(record.id) {
                loading().labels.entry(keyword.data.kind as u32).or_default().push(form);
            }
        }
        // Of everything else that recipes make, only the type matters.
        for record in last.values().filter(|record| order_of(record.tag).is_none()) {
            if let Some(form) = game.create_form(record.tag) {
                add(record.id, form.address);
            }
        }
        for record in &order {
            loading().plugin = Some(plugins[record.plugin].clone());
            let form = addresses[&record.id.0];
            game.with_actor_values(|| call!(game, LINK_FORM, fn(Object), form));
        }
        loading().plugin = None;
        let all = room(ALL_FORMS_SIZE);
        write_array(all + RECIPES, forms.recipes.iter().map(|recipe| addresses[&recipe.id.0]).collect());
        Self { forms, addresses, all }
    }

    /// Lets the game find its recipes. It cannot any more once a form was made.
    pub fn show(&self) {
        write(ALL_FORMS, 0, self.all);
    }

    #[track_caller]
    pub fn address(&self, id: FormId) -> Object {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    /// A default object of the owner.
    pub fn named<T>(&self, name: &str) -> Link<T> {
        Link::new(named(&self.forms, name).unwrap_or_else(|| panic!("no default object {name}")))
    }

    pub fn recipes(&self) -> Recipes<'_> {
        let labels = RecipeLabels {
            scrap: Some(self.named("WorkshopScrappableKeyword")),
            always_shown: Some(self.named("WorkshopAlwaysShowIcon")),
        };
        Recipes::new(&self.forms, labels)
    }

    pub fn catalog(&self) -> Catalog<'_> {
        Catalog::new(&self.forms, BenchForms::find(&self.forms))
    }

    /// Everything that the game has a form for, but for keywords and recipes.
    pub fn bases(&self) -> Vec<FormId> {
        let is_base = |id: &FormId| {
            self.forms
                .type_of(*id)
                .is_some_and(|tag| ![Keyword::TAG, Recipe::TAG, FormList::TAG, Global::TAG].contains(&tag))
        };
        self.addresses.keys().copied().map(FormId).filter(is_base).collect()
    }
}

/// A plugin with these records, which is not packed.
fn contents<'a>(records: impl Iterator<Item = &'a Raw>) -> Vec<u8> {
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    for Raw { tag, local, flags, version, data, .. } in records {
        contents.extend(tag.0);
        let head = [data.len() as u32, *flags, *local, 0, (*version).into()];
        contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
        contents.extend(data);
    }
    contents
}

fn field(tag: Tag, data: &[u8]) -> Vec<u8> {
    let size = u16::try_from(data.len()).unwrap();
    [&tag.0[..], &size.to_le_bytes(), data].concat()
}

/// The official plugins that the owner has, with the records that are read here. Of everything else that a recipe can
/// make, there is a record without anything.
fn records() -> (Vec<Plugin>, Vec<Raw>) {
    /// Groups without anything that recipes make, which are most of each plugin.
    const SKIPPED: [Tag; 5] = [Tag(*b"CELL"), Tag(*b"WRLD"), Tag(*b"QUST"), Tag(*b"NAVI"), Tag(*b"PACK")];

    fn read(items: Items<'_>, place: usize, plugin: &Plugin, records: &mut Vec<Raw>) {
        /// The flags of a record that only changes a part of a form, and of a packed one, which ours are not.
        const PARTIAL: u32 = 0x4000;
        const IS_PACKED: u32 = 0x4_0000;
        for item in items {
            match item.unwrap() {
                Item::Group(Group { kind: GroupKind::Type(tag), .. }) if SKIPPED.contains(&tag) => {}
                Item::Group(group) => read(group.items, place, plugin, records),
                Item::Record(record) if record.flags & PARTIAL != 0 => {}
                Item::Record(record) => {
                    let is_read = READ.contains(&record.tag) || record.tag == DefaultObject::TAG;
                    let data = if is_read { record.data().unwrap() } else { Default::default() };
                    // Scripts need a machine, and the texts are in files that this test does without.
                    let without = [Tag(*b"VMAD"), Tag(*b"FULL"), Tag(*b"DESC")];
                    let parts = Fields::new(&data).map(Result::unwrap).filter(|part| !without.contains(&part.tag));
                    let data = parts.flat_map(|part| field(part.tag, part.data)).collect();
                    let (tag, flags, version) = (record.tag, record.flags & !IS_PACKED, record.version);
                    let (local, id) = (record.id, plugin.form_id(record.id));
                    records.push(Raw { tag, id, local, flags, version, data, plugin: place });
                }
            }
        }
    }

    let is_official = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_str().unwrap();
        name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on))
    };
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().filter(is_official).map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let plugins = order.plugins().to_vec();
    let mut records = Vec::new();
    for (place, plugin) in plugins.iter().enumerate() {
        read(plugin::read(&contents[&plugin.name]).unwrap().1, place, plugin, &mut records);
    }

    // What recipes and lists name.
    let mut wanted = HashSet::new();
    for record in records.iter().filter(|record| [Recipe::TAG, FormList::TAG].contains(&record.tag)) {
        let links = Fields::new(&record.data).map(Result::unwrap);
        for field in links {
            // Each ingredient has its count behind it.
            let size = match &field.tag.0 {
                b"CNAM" | b"LNAM" => 4,
                b"FVPA" => 8,
                _ => continue,
            };
            let ids = field.data.chunks_exact(size).map(|link| u32::from_le_bytes(link[..4].try_into().unwrap()));
            wanted.extend(ids.map(|id| plugins[record.plugin].form_id(id)));
        }
    }
    records.retain(|record| KEPT.contains(&record.tag) || READ.contains(&record.tag) || wanted.contains(&record.id));
    add_rare_recipes(&mut records);
    (plugins, records)
}

/// Adds what the official plugins do not have: deleted recipes, and things with a recipe that builds them and another one
/// that says what they give. The building menu gets a list for a label, which
/// has another list with nothing but the same label.
fn add_rare_recipes(records: &mut Vec<Raw>) {
    const IS_DELETED: u32 = 0x20;
    /// How many of the recipes between two such ones are left as they are.
    const DISTANCE: usize = 40;
    /// The numbers of the new recipes in the main plugin.
    const NEW: u32 = 0x00f0_0000;
    const NEW_LIST: u32 = 0x00f1_0000;
    const INNER_LIST: u32 = 0x00f1_0001;
    /// The fields with the name, the form, the product and the categories.
    const NAME: Tag = Tag(*b"EDID");
    const FORM: Tag = Tag(*b"DATA");
    const PRODUCT: Tag = Tag(*b"CNAM");
    const CATEGORIES: Tag = Tag(*b"FNAM");
    /// The field of a list for each form in it.
    const LISTED: Tag = Tag(*b"LNAM");
    let fields = |record: &Raw| -> Vec<(Tag, Vec<u8>)> {
        Fields::new(&record.data).map(Result::unwrap).map(|field| (field.tag, field.data.to_vec())).collect()
    };
    let value = |record: &Raw, tag: Tag| fields(record).into_iter().find(|field| field.0 == tag).map(|field| field.1);
    let has_label = |record: &Raw, label: &[u8]| {
        value(record, CATEGORIES).is_some_and(|labels| labels.as_chunks::<4>().0.iter().any(|other| other == label))
    };
    let named = |wanted: &[u8]| {
        let mut objects = records.iter().filter(|record| record.tag == DefaultObject::TAG);
        let object = objects.find(|record| value(record, NAME).is_some_and(|name| name == wanted));
        object.and_then(|object| value(object, FORM)).expect("a default object")
    };
    let scrap = named(b"WorkshopScrappableKeyword\0");
    let menu = named(b"WorkshopMenuRootFormList_DO\0");

    let recipes: Vec<_> = records.iter().filter(|record| record.tag == Recipe::TAG && record.plugin == 0).collect();
    let mut added = Vec::new();
    for (number, pair) in (NEW..).zip(recipes.windows(2).step_by(DISTANCE)) {
        let Some(product) = value(pair[0], PRODUCT) else { continue };
        let data = fields(pair[1]).into_iter().filter(|(tag, _)| *tag != CATEGORIES);
        let data = data.map(|(tag, data)| if tag == PRODUCT { (tag, product.clone()) } else { (tag, data) });
        let data = data.chain([(CATEGORIES, scrap.clone())]).flat_map(|(tag, data)| field(tag, &data)).collect();
        let Raw { tag, flags, version, .. } = *pair[1];
        added.push(Raw { tag, id: FormId(number), local: number, flags, version, data, plugin: 0 });
    }
    let label = recipes.iter().filter_map(|recipe| value(recipe, CATEGORIES)).map(|labels| labels[..4].to_vec());
    let label = label.max_by_key(|label| recipes.iter().filter(|recipe| has_label(recipe, label)).count());
    let label = field(LISTED, &label.expect("a label"));
    let outer = [label.clone(), field(LISTED, &INNER_LIST.to_le_bytes())].concat();
    for (number, data) in [(NEW_LIST, outer), (INNER_LIST, label)] {
        added.push(Raw {
            tag: FormList::TAG,
            id: FormId(number),
            local: number,
            flags: 0,
            version: 131,
            data,
            plugin: 0,
        });
    }
    for record in records.iter_mut().filter(|record| record.local.to_le_bytes() == menu[..]) {
        record.data.extend(field(LISTED, &NEW_LIST.to_le_bytes()));
    }
    let recipes = records.iter_mut().filter(|record| record.tag == Recipe::TAG);
    recipes.skip(DISTANCE / 2).step_by(DISTANCE).for_each(|record| record.flags |= IS_DELETED);
    records.extend(added);
}
