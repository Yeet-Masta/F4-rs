//! The game with all that it needs to say how people get into furniture: the sets of animations of all races, the idles of
//! all plugins, and the files about clips and events. Nothing of these stands in for the original here.

use std::{
    collections::HashMap,
    ffi::{CString, c_char},
    sync::{Mutex, PoisonError},
};

use f4_animation::library::{AnimationSet, Clips, Events, GraphId, LabelKind, Role};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId,
    condition::{Condition, Conditions},
    race::Race,
};
use f4_oracle::{game::Game, records::GameForm, shading::Memory};
use f4_world::furniture::foresight::{About, Foresight};

use crate::{
    files,
    original::{Address, Replaced, Scrap, Text, field, functions, is_true, object, set_field},
    plugins::{Plugins, plugins},
    streams::{Arena, with_reader, with_stream},
    world::{Kinds, Label, Step, graph_files, world},
};

/// Where a form has its flags and its number.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
/// The flag of a form that a plugin has deleted.
const IS_DELETED: u32 = 0x20;
/// Where something has the table of functions for its labels.
pub const LABELS: usize = 0x50;
/// Where our labels have their kind, which the game asks another function for.
const KIND: usize = 0x100;
/// The actions for getting into furniture and out of it, and their places among the default objects.
pub const ACTIONS: [(FormId, usize); 2] = [(FormId(0x2_248f), 138), (FormId(0x2_248d), 139)];

/// What the stand-ins look at.
#[derive(Default)]
struct Scene {
    /// Forms by their numbers.
    forms: HashMap<u32, Address>,
    /// Makes up what conditions say.
    seed: u32,
    /// The labels of who uses something, and of what is used.
    labels: [Vec<Address>; 2],
    /// The same labels by their numbers, which markers have until the game looks for their forms.
    numbers: [Vec<Label>; 2],
    /// The default objects.
    objects: Address,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn with_scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

extern "win64" fn form_by_number(id: u32) -> Address {
    with_scene(|scene| scene.forms.get(&id).copied().unwrap_or(0))
}

extern "win64" fn nothing() {}

extern "win64" fn default_objects() -> Address {
    with_scene(|scene| scene.objects)
}

/// Stands for `HasKeyword` of who uses something and of what is used, which say which of them they are.
unsafe extern "win64" fn has_label(labeled: Address, label: Address, _: Address) -> bool {
    // SAFETY: the game passes one of the two.
    let which: u32 = unsafe { field(labeled, 8) };
    with_scene(|scene| {
        let number = Label::try_from(label).ok();
        scene.labels[which as usize].contains(&label)
            || number.is_some_and(|number| scene.numbers[which as usize].contains(&number))
    })
}

/// Stands for `CollectAllKeywords`.
unsafe extern "win64" fn all_labels(labeled: Address, found: *mut Scrap<Address>, _: Address) {
    // SAFETY: as above, and the game has made room for 32.
    unsafe {
        let which: u32 = field(labeled, 8);
        let labels = with_scene(|scene| scene.labels[which as usize].clone());
        (*found).fill(&labels);
    }
}

/// Stands for `BGSKeyword::GetIndexForTypedKeyword`, which gives no place for labels of another kind.
unsafe extern "win64" fn place_of_label(label: *const Memory, kind: u32) -> u16 {
    // SAFETY: the game passes one of our labels.
    if unsafe { (*label).get::<u32>(KIND) } == kind { 0 } else { u16::MAX }
}

/// Stands for `GetModel` of men and of women.
unsafe extern "win64" fn project_of_body(model: Address) -> *const c_char {
    // SAFETY: the address of the text is behind the table.
    unsafe { field(model, 8) }
}

/// Stands for what asks about the conditions of an idle before somebody does anything. `tests/idles` compares that one.
unsafe extern "win64" fn conditions_hold(conditions: Address, _: Address, filter: *const *const u32) -> bool {
    /// Where an idle has its conditions.
    const CONDITIONS: usize = 0x20;
    // SAFETY: the conditions are in an idle, and a filter begins with the bits for entries.
    let (id, entries): (u32, u32) = unsafe { (field(conditions - CONDITIONS, NUMBER), (*filter).read()) };
    let seed = with_scene(|scene| scene.seed);
    holds(seed, entries, FormId(id))
}

/// Whether the conditions of an idle are true for both sides. Answers to single ones are made up.
pub fn holds(seed: u32, entries: u32, idle: FormId) -> bool {
    static CONDITIONS: std::sync::LazyLock<HashMap<FormId, &'static Conditions>> =
        std::sync::LazyLock::new(|| plugins().idles.iter().map(|idle| (idle.id, &idle.record.conditions)).collect());
    let about = About { is_alone: false, has_graph: true };
    let answer = |condition: &Condition| seed == 0 || is_true(seed, condition.function.into());
    Foresight { entries, asks_others: false }.holds(CONDITIONS[&idle], about, answer)
}

/// What the game has loaded.
pub struct Stage {
    labels: HashMap<Label, Box<Memory>>,
    sets: Box<Memory>,
    _manager: Box<Memory>,
    _objects: Box<Memory>,
    _replaced: Replaced,
    idles: HashMap<Address, FormId>,
    /// What we have read out of the same files.
    pub events: Events,
    pub clips: Clips,
    /// The store for clips of the game: an `AnimationClipDataSingleton`.
    store: Address,
}

/// The one store for the sets of animations.
const SETS: Address = 0x1_458c_ed70;

impl Stage {
    pub fn new(game: &mut Game) -> Self {
        // SAFETY: these stand for functions with the same signatures: `GetFormByNumericID`, `AddCompileIndex`,
        // `TESCondition::InitItem`, and those that are named above.
        let _replaced = unsafe {
            Replaced::new(
                game,
                &[
                    (0x1_4015_2c90, form_by_number as *const _),
                    (0x1_4015_49f0, nothing as *const _),
                    (0x1_4072_aae0, nothing as *const _),
                    (0x1_4006_b2a0, default_objects as *const _),
                    (0x1_4056_8ff0, place_of_label as *const _),
                    (0x1_405a_c7c0, conditions_hold as *const _),
                ],
            )
        };
        let (events, _) = files::events(game.behaviors());
        let plugins = plugins();
        let (_manager, _objects, idles) = load_idles(game, plugins);
        let sets = Memory::new();
        // SAFETY: the signature of the constructor of the store for sets, which also makes it the only one.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(0x1_4003_0140)(sets.address()) };
        // SAFETY: as above.
        assert_eq!(unsafe { *game.global::<Address>(SETS) }, sets.address());
        let (clips, store) = load_clips(game);
        let labels = HashMap::new();
        let mut stage = Self { labels, sets, _manager, _objects, _replaced, idles, events, clips, store };
        stage.load_sets(game);
        stage
    }

    /// A label as the game has it. All of them are made here.
    fn label(&mut self, label: Label) -> Address {
        /// `KeywordType::kAnimArchetype` and `kAnimGender`.
        const ARCHETYPE: u32 = 7;
        const GENDER: u32 = 14;
        let made = self.labels.entry(label).or_insert_with(|| {
            let mut made = object(4, functions(&[]));
            let kind = match world().forms.kind(label) {
                LabelKind::Archetype => ARCHETYPE,
                LabelKind::Gender => GENDER,
                LabelKind::Other => 0,
            };
            made.set(KIND, kind);
            made.set(NUMBER, label);
            made
        });
        made.address()
    }

    fn labels(&mut self, labels: &[Label]) -> Vec<Address> {
        labels.iter().map(|&label| self.label(label)).collect()
    }

    fn load_sets(&mut self, game: &Game) {
        for step in &world().steps {
            match step {
                // SAFETY: the signatures of `ClearSubGraphData` and `AddMatchedRace`.
                Step::Uses(race, other) => unsafe {
                    game.function::<unsafe extern "win64" fn(Address, u32)>(0x1_4003_0600)(self.sets.address(), race.0);
                    let link: unsafe extern "win64" fn(Address, u32, u32) -> bool = game.function(0x1_4003_0420);
                    link(self.sets.address(), race.0, other.0);
                },
                Step::Add(race, from, set) => self.add_set(game, *race, *from, set),
            }
        }
        // SAFETY: the signature of `InitializeSubGraphData`, which sorts them.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(0x1_4003_0760)(self.sets.address()) };
    }

    fn add_set(&mut self, game: &Game, race: FormId, from: FormId, set: &AnimationSet<Label>) {
        type Labels = *const Scrap<Address>;
        type Add =
            unsafe extern "win64" fn(Address, u32, u32, *const u32, Labels, Labels, bool, *const Text, Address) -> bool;
        let (labels, targets) = (self.labels(&set.labels), self.labels(&set.target_labels));
        let folders = Arena::new(game);
        set.folders.iter().for_each(|folder| folders.add_text(game, folder));
        // SAFETY: the signature of `AddSubGraphData`.
        unsafe {
            game.function::<Add>(0x1_4003_01e0)(
                self.sets.address(),
                race.0,
                from.0,
                &(set.role as u32),
                &Scrap::of(&labels),
                &Scrap::of(&targets),
                set.is_first_person,
                &Text::new(&set.behavior),
                folders.address(),
            );
        }
    }

    /// Lets both read a made-up graph: its clips, and what these play with its folders.
    pub fn add(&mut self, game: &Game, id: GraphId, clips: &[u8], animations: &[u8]) {
        type Load = unsafe extern "win64" fn(Address, Address, *const u64, bool) -> bool;
        self.clips.add_behavior(clips).unwrap();
        self.clips.add_graph(id, animations).unwrap();
        with_reader(game, clips, |reader| {
            // SAFETY: the signature of `ReadClipGeneratorDataHelper`. The time of the file is not used.
            assert!(unsafe { game.function::<Load>(0x1_4160_fd70)(self.store, reader, &0, true) });
        });
        load_graph(game, id, animations);
    }

    /// The idle at an address.
    pub fn idle(&self, address: Address) -> FormId {
        self.idles[&address]
    }

    /// Says who uses what, by their labels. Conditions are all true for the `seed` 0.
    pub fn set(&mut self, seed: u32, user: &[Label], used: &[Label]) {
        let labels = [self.labels(user), self.labels(used)];
        with_scene(|scene| {
            scene.seed = seed;
            scene.labels = labels;
            scene.numbers = [user.to_vec(), used.to_vec()];
        });
    }
}

/// Something that has labels: whoever uses something, or what is used.
pub fn labeled(which: u32, virtuals: &'static [Address; 0x120]) -> Box<Memory> {
    let mut labeled = object(0x40, virtuals);
    labeled.set(LABELS, functions(&[(8, has_label as *const _), (0x10, all_labels as *const _)]));
    labeled.set(LABELS + 8, which);
    labeled
}

/// A race as the game has it, as far as its graphs need it.
pub struct OriginalRace {
    pub race: Box<Memory>,
    _projects: [CString; 2],
}

impl OriginalRace {
    pub fn new(id: FormId, race: &Race) -> Self {
        /// Where it has its flags, and the models of men and of women.
        const RACE_FLAGS: usize = 0x1d8;
        const BODIES: [usize; 2] = [0x2e8, 0x318];
        let projects =
            race.behaviors.each_ref().map(|model| CString::new(model.path.as_deref().unwrap_or_default()).unwrap());
        let mut original = Memory::new();
        original.set(NUMBER, id);
        original.set(RACE_FLAGS, race.numbers.flags);
        for (place, project) in BODIES.iter().zip(&projects) {
            original.set(*place, functions(&[(0x38, project_of_body as *const _)]));
            original.set(place + 8, project.as_ptr());
        }
        Self { race: original, _projects: projects }
    }
}

/// Lets the game load all idles into their trees.
fn load_idles(game: &Game, plugins: &Plugins) -> (Box<Memory>, Box<Memory>, HashMap<Address, FormId>) {
    /// The one `TESIdleManager` of the game.
    const MANAGER: Address = 0x1_458d_0aa0;
    let manager = Memory::new();
    // SAFETY: the signature of its constructor.
    unsafe {
        game.function::<unsafe extern "win64" fn(Address)>(0x1_405a_a120)(manager.address());
        *game.global::<Address>(MANAGER) = manager.address();
    }
    let mut objects = Memory::new();
    for (place, &id) in (0_u32..).zip(&plugins.actions) {
        let form = game.create_form(Tag(*b"AACT")).unwrap();
        // SAFETY: a `BGSAction` has its place there.
        unsafe { set_field(form.address, 0x28, place) };
        with_scene(|scene| scene.forms.insert(id.0, form.address));
        if let Some((_, place)) = ACTIONS.iter().find(|(action, _)| *action == id) {
            objects.set(0x20 + place * 8, form.address);
        }
    }
    with_scene(|scene| scene.objects = objects.address());
    let mut idles: HashMap<FormId, Address> = HashMap::new();
    for loaded in &plugins.idles {
        let tag = Tag(*b"IDLE");
        let address = match idles.get(&loaded.id) {
            Some(&address) => {
                game.load_form_again(&GameForm { address }, tag, loaded.version, &loaded.data);
                address
            }
            None => game.load_form(tag, loaded.version, &loaded.data).address,
        };
        // SAFETY: all forms have their flags and their number there.
        unsafe {
            let flags: u32 = field(address, FLAGS);
            let deleted = if loaded.is_deleted { IS_DELETED } else { 0 };
            set_field(address, FLAGS, flags & !IS_DELETED | deleted);
            set_field(address, NUMBER, loaded.id);
        }
        idles.insert(loaded.id, address);
        with_scene(|scene| scene.forms.insert(loaded.id.0, address));
    }
    // SAFETY: the signature of `InitLoadedIdles`.
    unsafe { game.function::<unsafe extern "win64" fn(Address)>(0x1_405a_a3b0)(manager.address()) };
    (manager, objects, idles.into_iter().map(|(id, address)| (address, id)).collect())
}

/// Lets both read the clips of all graphs that are for furniture.
fn load_clips(game: &mut Game) -> (Clips, Address) {
    const SINGLE_FILE: &str = r"Meshes\AnimTextData\BehaviorClipInformationAndSubgraphAnimationOffsetsSingleFile.txt";
    let mut clips = Clips::read(&game.behaviors().file(SINGLE_FILE).unwrap()).unwrap();
    // The game makes its own store before it knows the files, so this is another one, which becomes the only one.
    let store = Box::leak(Memory::new());
    // SAFETY: the signature of the constructor of `AnimationClipDataSingleton`. The store stays.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4160_e050)(store) };
    let sets = world().steps.iter().filter_map(|step| match step {
        Step::Add(_, _, set) if set.role == Role::Furniture => Some(set.id()),
        _ => None,
    });
    let files = graph_files(game.behaviors(), "AnimationOffsets");
    let mut ids: Vec<GraphId> = sets.collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let Some(path) = files.get(&id) else { continue };
        let data = game.behaviors().file(path).unwrap();
        clips.add_graph(id, &data).unwrap();
        load_graph(game, id, &data);
    }
    (clips, store.address())
}

/// Lets the game read a file in `AnimationOffsets`.
fn load_graph(game: &Game, id: GraphId, contents: &[u8]) {
    type Load = unsafe extern "win64" fn(*const Memory, *const c_char, Address) -> bool;
    let path = CString::new(format!(r"Meshes\AnimTextData\AnimationOffsets\{id}.txt")).unwrap();
    let data = Memory::new();
    with_stream(game, contents, |stream| {
        // SAFETY: the signature of `SubgraphAndOffsetDBData::LoadImpl`, which only writes the number into the object.
        unsafe { game.function::<Load>(0x1_4161_94d0)(&raw const *data, path.as_ptr(), stream) };
    });
}
