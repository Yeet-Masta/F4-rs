//! What somebody can do with a thing: the sets of animations for it, the idles that these have, and their clips.

use std::{
    ffi::{CStr, CString, c_char},
    sync::{Mutex, PoisonError},
};

use f4_animation::{
    idles::interactions::{
        self, Attack, Files, Graph, GraphEvent, Sex, attacks, find, interaction, own_graphs, sets_for,
    },
    library::{AnimationSet, GraphId, LabelKind, Races, Role},
};
use f4_core::{name::Name, random::Random};
use f4_forms::{
    FormId,
    condition::{Comparison, Condition, Conditions, Parameter, ParametersAre, Subject, Value},
};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_world::furniture::foresight::{About, Foresight};

use crate::{
    original::{Address, Replaced, Scrap, Text, field, function, functions, is_true, object, some},
    plugins::plugins,
    trees::{Original, with_both},
};

const RACE: u32 = 0x1_3746;
/// The place of the action for getting into furniture among the default objects.
const ENTER: u32 = 138;

/// What the stand-ins look at.
#[derive(Default)]
struct Scene {
    seed: u32,
    /// The sets of the race for what is asked, and how the game sees them.
    sets: Vec<AnimationSet<u32>>,
    original_sets: Vec<Set>,
    /// The names that the sets have for the game, for as long as it needs them.
    labels: [Vec<u32>; 2],
    /// The graphs of men and women, if the race has them.
    bodies: [Option<Graph>; 2],
    action: Address,
    events: Vec<GraphEvent>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn with_scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// A `SubGraphData`, as far as the choice needs it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Set {
    id: u64,
    labels: Few,
    target_labels: Few,
    _a: [u64; 7],
}

/// A `BSTSmallArray` of addresses that are elsewhere.
#[repr(C)]
#[derive(Clone, Copy)]
struct Few {
    capacity: u64,
    items: *const Address,
    count: u64,
}

// SAFETY: the lists that it points to are never changed or freed.
unsafe impl Send for Few {}

const _: () = assert!(size_of::<Set>() == 0x70);

impl Few {
    fn new(items: &[u32]) -> Self {
        let items: Vec<Address> = items.iter().map(|&item| item as Address).collect();
        let items = items.leak();
        Self { capacity: items.len() as u64, items: items.as_ptr(), count: items.len() as u64 }
    }
}

/// Made-up answers about files, which the stand-ins and our side give alike.
struct MadeUp(u32);

impl MadeUp {
    fn chance(&self, parts: &[&str], most: u32) -> u32 {
        let sum = parts
            .iter()
            .flat_map(|part| part.bytes())
            .fold(self.0, |sum, letter| sum.wrapping_mul(31).wrapping_add(u32::from(letter.to_ascii_lowercase())));
        Random::new(sum).below(most)
    }
}

impl Files for MadeUp {
    fn clip_for(&self, behavior: Name, event: Name) -> Option<Name> {
        let clip = self.chance(&[&behavior, &event], 9);
        (clip > 0 && !event.is_empty()).then(|| Name::new(&format!("Clip{clip}")))
    }

    fn has_clip(&self, graph: GraphId, clip: Name, animation: Option<Name>) -> bool {
        self.chance(&[&graph.to_string(), &clip, animation.as_deref().unwrap_or_default()], 5) > 0
    }

    fn exists(&self, path: &str) -> bool {
        self.chance(&[path], 3) == 0
    }
}

/// The graph whose idles another one uses.
fn idles_of(behavior: Name) -> Name {
    behavior.strip_prefix("Wrapped").map_or(behavior, Name::new)
}

unsafe fn read(text: *const Text) -> String {
    // SAFETY: the game passes one of its names.
    unsafe { text.read() }.read()
}

/// Stands for `HasKeyword`. Labels are their own addresses here.
unsafe extern "win64" fn has_label(labeled: Address, label: Address, _: Address) -> bool {
    // SAFETY: who uses it and what is used say which of them they are.
    let which: u32 = unsafe { field(labeled, 8) };
    with_scene(|scene| scene.labels[which as usize].contains(&(label as u32)))
}

/// Stands for `CollectAllKeywords`.
unsafe extern "win64" fn all_labels(labeled: Address, found: *mut Scrap<Address>, _: Address) {
    with_scene(|scene| {
        // SAFETY: as above, and the game has made room for 32.
        unsafe {
            let which: u32 = field(labeled, 8);
            let labels: Vec<Address> = scene.labels[which as usize].iter().map(|&label| label as Address).collect();
            (*found).fill(&labels);
        }
    });
}

/// Stands for `ForEachDataOfRace`.
unsafe extern "win64" fn each_set(_: Address, race: u32, role: *const u32, is_first_person: bool, action: Address) {
    assert_eq!(race, RACE);
    let sets = with_scene(|scene| {
        // SAFETY: the game passes the address of a role.
        let role = Role::from_number(unsafe { role.read() } as u16).unwrap();
        let of_role = |set: &AnimationSet<u32>| (set.role, set.is_first_person) == (role, is_first_person);
        let sets = scene.sets.iter().zip(&scene.original_sets).filter(|(set, _)| of_role(set));
        sets.map(|(_, original)| *original).collect::<Vec<_>>()
    });
    let list = (sets.as_ptr(), sets.len() as u64, sets.len() as u64);
    // SAFETY: the signature of `ForEach` for an array of sets, which has its items, its capacity and its length.
    unsafe {
        let each: unsafe extern "win64" fn(*const (*const Set, u64, u64), Address) = function(0x1_4003_41c0);
        each(&raw const list, action);
    }
}

/// Stands for `RetrieveSubGraphData`.
unsafe extern "win64" fn set_by_id(
    _: Address,
    race: u32,
    id: *const u64,
    behavior: *mut Text,
    folders: Address,
) -> bool {
    assert_eq!(race, RACE);
    with_scene(|scene| {
        // SAFETY: the game passes the number of a set.
        let id = GraphId(unsafe { id.read() });
        let Some(set) = scene.sets.iter().find(|set| set.id() == id) else { return false };
        // SAFETY: the signature of `Add` for an arena of names, and a place for a name.
        unsafe {
            behavior.write(Text::new(&set.behavior));
            let add: unsafe extern "win64" fn(Address, *const c_char) = function(0x1_4060_9120);
            for folder in &set.folders {
                add(folders, CString::new(folder.as_str()).unwrap().as_ptr());
            }
        }
        true
    })
}

/// Stands for `GetRemappedBehaviorName`.
unsafe extern "win64" fn remap(behavior: *mut Text) -> bool {
    // SAFETY: the game passes one of its names.
    unsafe {
        let old = Name::new(&read(behavior));
        behavior.write(Text::new(&idles_of(old)));
        old != idles_of(old)
    }
}

/// Stands for `GetRootBehaviorGraphName` for a race.
unsafe extern "win64" fn body_of_race(_: Address, sex: u32, behavior: *mut Text, _: bool) -> bool {
    with_scene(|scene| {
        let Some(body) = &scene.bodies[sex as usize] else { return false };
        // SAFETY: the game passes a place for a name.
        unsafe { behavior.write(Text::new(&body.behavior)) };
        true
    })
}

/// Stands for `CreateID` for the path of a project.
unsafe extern "win64" fn id_of_body(project: *const c_char, id: *mut u64) -> bool {
    // SAFETY: the game passes one of the paths below, and a place for a number.
    unsafe { id.write(id_of_project(CStr::from_ptr(project).to_str().unwrap()).0) };
    true
}

/// A number for the project of a body. Some are not complete.
fn id_of_project(project: &str) -> GraphId {
    GraphId(if project.starts_with("Man") { 77 } else { 5 << 32 | 78 })
}

/// Stands for `GetModel` of men and of women, by where their model is.
unsafe extern "win64" fn project_of_body(model: Address) -> *const c_char {
    // SAFETY: the test has written the address of a text behind the table.
    unsafe { field(model, 8) }
}

/// Stands for `GetClipGeneratorForEvent`.
unsafe extern "win64" fn clip_for(behavior: *const Text, event: *const Text, clip: *mut Text) -> bool {
    with_scene(|scene| {
        // SAFETY: the game passes its names, and a place for one.
        unsafe {
            let found = MadeUp(scene.seed).clip_for(Name::new(&read(behavior)), Name::new(&read(event)));
            found.inspect(|found| clip.write(Text::new(found))).is_some()
        }
    })
}

/// Stands for `CreateAnimationClipInfoFromStoredData`.
unsafe extern "win64" fn has_clip(graph: *const u64, clip: *const Text, animation: *const Text, _: Address) -> bool {
    with_scene(|scene| {
        // SAFETY: the game passes its names and the number of a graph.
        unsafe {
            let animation = Some(read(animation)).filter(|name| !name.is_empty()).map(|name| Name::new(&name));
            MadeUp(scene.seed).has_clip(GraphId(graph.read()), Name::new(&read(clip)), animation)
        }
    })
}

/// Stands for `IsFileInHkxDB`.
unsafe extern "win64" fn exists(path: *const c_char) -> bool {
    // SAFETY: the game passes a text.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    with_scene(|scene| MadeUp(scene.seed).exists(path))
}

/// Stands for what asks about the conditions of an idle before somebody does anything.
unsafe extern "win64" fn conditions_hold(conditions: Address, _: Address, _: Address) -> bool {
    // SAFETY: the conditions are 0x20 behind the start of an idle, whose number is at 0x14.
    let id: u32 = unsafe { field(conditions - 0x20, 0x14) };
    with_scene(|scene| is_true(scene.seed, id))
}

/// Stands for `BGSDefaultObjectManager::QInstance`, whose only object is the action.
extern "win64" fn default_objects() -> Address {
    static OBJECTS: Mutex<Option<Box<Memory>>> = Mutex::new(None);
    let mut objects = OBJECTS.lock().unwrap_or_else(PoisonError::into_inner);
    let objects = objects.get_or_insert_with(Memory::new);
    objects.set(0x20 + ENTER as usize * 8, with_scene(|scene| scene.action));
    objects.address()
}

/// Stands for `ForEachImportantEventData`.
unsafe extern "win64" fn each_event(behavior: *const Text, action: *const *const [Address; 2]) {
    // SAFETY: the game passes one of its names.
    let behavior = Name::new(&unsafe { read(behavior) });
    for event in with_scene(|scene| events_of(&scene.events, scene.seed, behavior)) {
        let clips: Vec<Text> = event.clips.iter().map(|clip| Text::new(clip)).collect();
        let mut original = Memory::new();
        original.set(0, Text::new(&event.name));
        original.set(8, clips.len() as u32);
        original.set(0x10, clips.as_ptr());
        original.set(0x18, clips.len() as u32);
        original.set(0x20, event.is_motion_driven);
        // SAFETY: what collects them has the function for one of them second in its table, behind the destructor.
        unsafe {
            let visit: unsafe extern "win64" fn(Address, Address) -> u32 = std::mem::transmute((**action)[1]);
            visit(action.addr(), original.address());
        }
    }
}

/// Some of the events for each behavior graph.
fn events_of(events: &[GraphEvent], seed: u32, behavior: Name) -> Vec<GraphEvent> {
    events.iter().filter(|event| MadeUp(seed).chance(&[&behavior, &event.name], 2) == 0).cloned().collect()
}

/// Stands for `GetClipInformation` by the first clip of an event.
unsafe extern "win64" fn has_first_clip(_: Address, graph: *const u64, clip: *const Text, _: Address) -> bool {
    with_scene(|scene| {
        // SAFETY: the game passes one of its names and the number of a graph.
        unsafe { MadeUp(scene.seed).has_clip(GraphId(graph.read()), Name::new(&read(clip)), None) }
    })
}

/// An `InteractionData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Interaction {
    _clips: [u64; 4],
    graph: u64,
    animation: Text,
    idle: Address,
}

/// Somebody, something and a race, as the game has them.
struct Stage {
    user: Box<Memory>,
    thing: Box<Memory>,
    race: Box<Memory>,
    _projects: [CString; 2],
}

/// Where something has the table of functions for its labels.
const LABELS: usize = 0x50;
/// Where a race has its flags, and the models of men and of women.
const FLAGS: usize = 0x1d8;
const BODIES: [usize; 2] = [0x2e8, 0x318];
/// The flag of races whose men and women move alike.
const MOVE_ALIKE: u32 = 1 << 9;

impl Stage {
    fn new(projects: [&str; 2], move_alike: bool) -> Self {
        let labeled = |which: u32| {
            let mut thing = object(0x40, functions(&[]));
            thing.set(LABELS, functions(&[(8, has_label as *const _), (0x10, all_labels as *const _)]));
            thing.set(LABELS + 8, which);
            thing
        };
        let projects = projects.map(|project| CString::new(project).unwrap());
        let mut race = Memory::new();
        race.set(0x14, RACE);
        race.set(FLAGS, if move_alike { MOVE_ALIKE } else { 0 });
        for (place, project) in BODIES.iter().zip(&projects) {
            race.set(*place, functions(&[(0x38, project_of_body as *const _)]));
            race.set(place + 8, project.as_ptr());
        }
        Self { user: labeled(0), thing: labeled(1), race, _projects: projects }
    }
}

fn replaced(game: &mut Game) -> Replaced {
    // SAFETY: these stand for functions with the same signatures, which are named there.
    unsafe {
        Replaced::new(
            game,
            &[
                (0x1_4003_0e20, each_set as *const _),
                (0x1_4003_0ab0, set_by_id as *const _),
                (0x1_4002_af10, remap as *const _),
                (0x1_405b_3000, body_of_race as *const _),
                (0x1_414a_fe30, id_of_body as *const _),
                (0x1_4002_aec0, clip_for as *const _),
                (0x1_4080_1950, has_clip as *const _),
                (0x1_4080_3620, exists as *const _),
                (0x1_405a_c7c0, conditions_hold as *const _),
                (0x1_4006_b2a0, default_objects as *const _),
                (0x1_4002_aee0, each_event as *const _),
                (0x1_4160_e970, has_first_clip as *const _),
            ],
        )
    }
}

/// What a race and its sets are like in one case.
struct Case {
    races: Races<u32, u32>,
    bodies: [Option<Graph>; 2],
    move_alike: bool,
    sex: Option<Sex>,
    user: Option<Vec<u32>>,
    thing: Vec<u32>,
    is_first_person: bool,
    role: Role,
}

impl Case {
    fn new(random: &mut Random, graphs: &[Name], action: FormId, has_idles: impl Fn(Name, FormId) -> bool) -> Self {
        let mut races = Races::default();
        let with_idles: Vec<Name> = graphs.iter().copied().filter(|&graph| has_idles(graph, action)).collect();
        let role = if random.below(4) == 0 { Role::Weapon } else { Role::Furniture };
        for number in 0..random.below(14) {
            let graph = with_idles[random.below(with_idles.len() as u32) as usize];
            let wrap = if random.below(3) == 0 { "Wrapped" } else { "" };
            let set = AnimationSet {
                behavior: Name::new(&format!("{wrap}{graph}")),
                role,
                is_first_person: random.below(8) == 0,
                labels: some(random, &[1, 2, 3, 4], 3),
                target_labels: [vec![10], some(random, &[11, 12, 13], 2)].concat(),
                folders: (0..=random.below(3)).map(|folder| format!("Folder{number}{folder}")).collect(),
            };
            races.add(RACE, RACE, set, |label| match label {
                3 => LabelKind::Gender,
                4 => LabelKind::Archetype,
                _ => LabelKind::Other,
            });
        }
        let mut body = |project: &str| {
            let behavior = with_idles[random.below(with_idles.len() as u32) as usize];
            (random.below(6) > 0).then(|| Graph {
                id: id_of_project(project),
                behavior,
                idles: behavior,
                folders: Vec::new(),
            })
        };
        let bodies = [body("Man.hkx"), body("Woman.hkx")];
        Self {
            races,
            bodies,
            move_alike: random.below(4) == 0,
            sex: [None, Some(Sex::Male), Some(Sex::Female)][random.below(3) as usize],
            user: (random.below(6) > 0).then(|| some(random, &[1, 2, 3, 4, 5], 2)),
            thing: [vec![10], some(random, &[11, 12, 13, 14], 2)].concat(),
            is_first_person: random.below(8) == 0,
            role,
        }
    }

    fn sets(&self) -> Vec<&AnimationSet<u32>> {
        sets_for(&self.races, RACE, self.role, self.is_first_person, self.user.as_deref(), Some(&self.thing))
    }

    /// The graphs of a body with those of these sets.
    fn graphs(&self, sets: &[&AnimationSet<u32>]) -> Vec<Graph> {
        let mut graphs = own_graphs(self.bodies.each_ref().map(Option::as_ref), self.move_alike, self.sex);
        graphs.extend(sets.iter().map(|set| Graph {
            id: set.id(),
            behavior: set.behavior,
            idles: idles_of(set.behavior),
            folders: set.folders.clone(),
        }));
        graphs
    }

    fn set_scene(&self, seed: u32, action: Address) -> Stage {
        let sets: Vec<_> = self.races.sets_of(RACE).cloned().collect();
        with_scene(|scene| {
            scene.seed = seed;
            scene.original_sets = sets
                .iter()
                .map(|set| Set {
                    id: set.id().0,
                    labels: Few::new(&set.labels),
                    target_labels: Few::new(&set.target_labels),
                    _a: [0; 7],
                })
                .collect();
            scene.sets = sets;
            scene.labels = [self.user.clone().unwrap_or_default(), self.thing.clone()];
            scene.bodies = self.bodies.clone();
            scene.action = action;
        });
        Stage::new(["Man.hkx", "Woman.hkx"], self.move_alike)
    }

    fn sex(&self) -> i32 {
        match self.sex {
            None => -1,
            Some(Sex::Male) => 0,
            Some(Sex::Female) => 1,
        }
    }
}

#[test]
#[ignore = "needs the game and its files"]
fn the_same_can_be_done_with_things() {
    type Collect = unsafe extern "win64" fn(
        Address,
        i32,
        bool,
        u32,
        u32,
        Address,
        Address,
        *const u32,
        *mut Scrap<Interaction>,
    ) -> bool;
    /// `CollectInteractionData` for something in the world, and for what only has labels.
    const FOR_THING: usize = 0x1_4019_9140;
    const FOR_LABELS: usize = 0x1_4019_8e80;

    with_both(|game, original, trees| {
        let _replaced = replaced(game);
        let plugins = plugins();
        let graphs = plugins.graphs();
        let actions: Vec<FormId> = plugins
            .actions
            .iter()
            .copied()
            .filter(|&action| graphs.iter().filter(|&&graph| trees.root(graph, action).is_some()).count() > 3)
            .collect();
        let random = &mut Random::new(21);
        let (mut found, mut with_animation, mut nothing) = (0, 0, 0);
        for seed in 0..6_000 {
            let action = actions[random.below(actions.len() as u32) as usize];
            let case = Case::new(random, &graphs, action, |graph, action| trees.root(graph, action).is_some());
            let stage = case.set_scene(seed, original.action(action));
            let (place, used) = if seed % 3 == 0 { (FOR_LABELS, LABELS) } else { (FOR_THING, 0) };
            let filter = [u32::MAX, 0];
            let mut theirs = Scrap::empty();
            let user = if case.user.is_some() { stage.user.address() } else { 0 };
            // SAFETY: the signature of both.
            let any = unsafe {
                game.function::<Collect>(place)(
                    stage.race.address(),
                    case.sex(),
                    case.is_first_person,
                    case.role as u32,
                    ENTER,
                    user,
                    stage.thing.address() + used,
                    filter.as_ptr(),
                    &raw mut theirs,
                )
            };
            let files = MadeUp(seed);
            let ours = find(trees, &case.graphs(&case.sets()), action, &files, |id| is_true(seed, id.0));
            let theirs: Vec<_> = theirs
                .items()
                .iter()
                .map(|theirs| {
                    let animation = theirs.animation.read().to_ascii_lowercase();
                    (Original::number(theirs.idle), GraphId(theirs.graph), animation)
                })
                .collect();
            let ours: Vec<_> = ours
                .iter()
                .map(|ours| {
                    let animation = ours.animation.as_deref().unwrap_or_default().to_ascii_lowercase();
                    (Some(ours.idle), ours.graph, animation)
                })
                .collect();
            assert_eq!(any, !ours.is_empty());
            assert_eq!(ours, theirs, "{seed}");
            found += ours.len();
            with_animation += ours.iter().filter(|(_, _, animation)| !animation.is_empty()).count();
            nothing += usize::from(ours.is_empty());
        }
        println!("{found} found, {with_animation} with an animation, {nothing} times none");
        assert!(found > 10_000 && with_animation > 1_000 && nothing > 300);
    });
}

/// A `BGSBehaviorRootData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Root {
    idles: Text,
    behavior: Text,
    id: u64,
    is_first_person: u64,
}

static RUNNING: Mutex<Vec<Graph>> = Mutex::new(Vec::new());

/// Stands for `GetBehaviorRootData`: the graphs that run for somebody.
unsafe extern "win64" fn running_graphs(_: Address, _: bool, found: *mut Scrap<Root>) -> bool {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    let root = |graph: &Graph| Root {
        idles: Text::new(&graph.idles),
        behavior: Text::new(&graph.behavior),
        id: graph.id.0,
        is_first_person: 0,
    };
    let roots: Vec<Root> = running.iter().map(root).collect();
    // SAFETY: the game has made room for 16.
    unsafe { (*found).fill(&roots) };
    !roots.is_empty()
}

static RACE_OF_ALL: Mutex<Address> = Mutex::new(0);

extern "win64" fn race_of(_: Address) -> Address {
    *RACE_OF_ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
#[ignore = "needs the game and its files"]
fn running_graphs_can_play_the_same() {
    type Collect = unsafe extern "win64" fn(Address, Address, u32, bool, *mut Scrap<Interaction>) -> bool;
    type OfIdle = unsafe extern "win64" fn(Address, Address, *const Text, *mut Scrap<Interaction>) -> bool;
    const COLLECT: usize = 0x1_4019_9410;
    const OF_IDLE: usize = 0x1_4019_9b60;

    with_both(|game, original, trees| {
        let _replaced = replaced(game);
        let plugins = plugins();
        let graphs = plugins.graphs();
        let has_idles = |graph, action| trees.root(graph, action).is_some();
        let actions = plugins.actions.iter().copied();
        let actions: Vec<FormId> =
            actions.filter(|&action| graphs.iter().filter(|&&graph| has_idles(graph, action)).count() > 3).collect();
        let random = &mut Random::new(24);
        let (mut found, mut alone) = (0, 0);
        for seed in 0..3_000 {
            let action = actions[random.below(actions.len() as u32) as usize];
            let case = Case::new(random, &graphs, action, has_idles);
            let stage = case.set_scene(seed, original.action(action));
            let running = case.graphs(&case.races.sets_of(RACE).take(4).collect::<Vec<_>>());
            running.clone_into(&mut RUNNING.lock().unwrap());
            *RACE_OF_ALL.lock().unwrap() = stage.race.address();
            let somebody =
                object(0x41, functions(&[(0x488, race_of as *const _), (0x4b8, running_graphs as *const _)]));
            let files = MadeUp(seed);
            let mut theirs = Scrap::empty();
            // SAFETY: the signature of `CollectActionIdlesAndInteractionData`.
            let any = unsafe { game.function::<Collect>(COLLECT)(somebody.address(), 0, ENTER, true, &raw mut theirs) };
            let read = |theirs: &Interaction| {
                (Original::number(theirs.idle), GraphId(theirs.graph), theirs.animation.read().to_ascii_lowercase())
            };
            let ours = find(trees, &running, action, &files, |id| is_true(seed, id.0));
            let written = |ours: &interactions::Interaction<FormId>| {
                let animation = ours.animation.as_deref().unwrap_or_default().to_ascii_lowercase();
                (Some(ours.idle), ours.graph, animation)
            };
            assert_eq!(any, !ours.is_empty());
            found += ours.len();
            let list: Vec<_> = ours.iter().map(written).collect();
            assert_eq!(list, theirs.items().iter().map(read).collect::<Vec<_>>(), "{seed}");

            let id = plugins.idles[random.below(plugins.idles.len() as u32) as usize].id;
            let animation = (random.below(2) == 0).then(|| r"Folder\Any.hkx".to_owned());
            let mut theirs = Scrap::empty();
            // SAFETY: the signature of `GetInteractionDataForIdle`.
            unsafe {
                let name = Text::new(animation.as_deref().unwrap_or_default());
                game.function::<OfIdle>(OF_IDLE)(
                    somebody.address(),
                    original.form(id),
                    &raw const name,
                    &raw mut theirs,
                );
            }
            let ours = running.iter().filter_map(|graph| interaction(trees, graph, id, animation.clone(), &files));
            let ours: Vec<_> = ours.map(|ours| written(&ours)).collect();
            assert_eq!(ours, theirs.items().iter().map(read).collect::<Vec<_>>(), "{seed} {id:?}");
            alone += ours.len();
        }
        println!("{found} found, {alone} for one idle");
        assert!(found > 5_000 && alone > 2_000);
    });
}

/// An `InteractionCombatData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct CombatData {
    _clip: [u64; 2],
    graph: u64,
    event: Text,
    is_motion_driven: bool,
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_attacks_are_found() {
    type ForSet = unsafe extern "win64" fn(Address, i32, *const u64, *mut Scrap<CombatData>) -> bool;
    type ForWeapons =
        unsafe extern "win64" fn(Address, i32, Address, *const Scrap<Address>, *mut Scrap<CombatData>) -> bool;
    const FOR_SET: usize = 0x1_4019_9fd0;
    const FOR_WEAPONS: usize = 0x1_4019_9dc0;

    let mut game = game();
    let _replaced = replaced(&mut game);
    let random = &mut Random::new(22);
    let graphs = ["One.hkx", "Two.hkx", "Three.hkx"].map(Name::new);
    let names = ["meleeStart", "MELEE", "mele", "syncAttackLeft", "SyncAttack", "attackStart", "reload", "melee_End"];
    let mut found = 0;
    for seed in 0..4_000 {
        let case = Case { role: Role::Weapon, ..Case::new(random, &graphs, FormId(1), |_, _| true) };
        let stage = case.set_scene(seed, 0);
        let events: Vec<GraphEvent> = names
            .iter()
            .map(|name| GraphEvent {
                name: Name::new(name),
                clips: (0..random.below(3)).map(|clip| Name::new(&format!("Clip{name}{clip}"))).collect(),
                is_motion_driven: random.below(2) == 0,
            })
            .collect();
        with_scene(|scene| scene.events = events.clone());
        let mut theirs = Scrap::empty();
        let sets: Vec<AnimationSet<u32>> = case.races.sets_of(RACE).cloned().collect();
        let (any, graphs) = if let (Some(set), true) = (sets.first(), seed % 2 == 0) {
            // SAFETY: the signature of `CollectCombatData` for one set.
            let any = unsafe {
                game.function::<ForSet>(FOR_SET)(stage.race.address(), case.sex(), &set.id().0, &raw mut theirs)
            };
            (any, case.graphs(&[set]))
        } else {
            let case = Case { is_first_person: false, ..case };
            let user = if case.user.is_some() { stage.user.address() + LABELS } else { 0 };
            let weapons = [stage.thing.address() + LABELS];
            // SAFETY: the signature of `CollectCombatData` for things with labels.
            let any = unsafe {
                game.function::<ForWeapons>(FOR_WEAPONS)(
                    stage.race.address(),
                    case.sex(),
                    user,
                    &Scrap::of(&weapons),
                    &raw mut theirs,
                )
            };
            (any, case.graphs(&case.sets()))
        };
        let files = MadeUp(seed);
        let ours = attacks(
            &graphs,
            |behavior| events_of(&events, seed, behavior),
            |graph, clip| files.has_clip(graph, clip, None),
        );
        let theirs: Vec<_> = theirs
            .items()
            .iter()
            .map(|theirs| (GraphId(theirs.graph), Name::new(&theirs.event.read()), theirs.is_motion_driven))
            .collect();
        found += ours.len();
        assert_eq!(any, !ours.is_empty());
        let ours: Vec<_> = ours
            .iter()
            .map(|&Attack { event, graph, is_motion_driven, .. }| (graph, event, is_motion_driven))
            .collect();
        assert_eq!(ours, theirs, "{seed}");
    }
    println!("{found} attacks");
    assert!(found > 3_000);
}

/// Stands for `TESConditionItem::IsTrue`, by the number of its function.
unsafe extern "win64" fn condition_holds(condition: Address, _: Address) -> bool {
    // SAFETY: the test has written its function there.
    let function: u16 = unsafe { field(condition, 0x18) };
    with_scene(|scene| {
        scene.labels[0].push(function.into());
        is_true(scene.seed, function.into())
    })
}

/// Stands for `HasAnimationGraphManager`, which gets a place inside of somebody.
unsafe extern "win64" fn has_graph(holder: Address) -> bool {
    // SAFETY: the test has written it there.
    unsafe { field(holder, 8) }
}

extern "win64" fn nothing() {}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_conditions_are_asked_before() {
    type Holds = unsafe extern "win64" fn(*const Address, *mut Memory, *const *const Foreseen) -> bool;
    /// An `EVENT_COLLECT_FILTER`.
    #[repr(C)]
    struct Foreseen {
        entries: u32,
        asks_others: bool,
    }
    /// The number of functions that conditions can have, with some that are none.
    const FUNCTIONS: u32 = 830;

    let mut game = game();
    // SAFETY: these stand for functions with the same signatures, which are named there. The constructor and the
    // destructor of `ScriptScopeData` only set what scripts would need.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            &[
                (0x1_4072_c530, condition_holds as *const _),
                (0x1_4081_cdb0, has_graph as *const _),
                (0x1_4072_b170, nothing as *const _),
                (0x1_4072_b1f0, nothing as *const _),
            ],
        )
    };
    let random = &mut Random::new(23);
    let mut truths = [0, 0];
    for seed in 0..60_000 {
        // Each function alone in many ways, and then several together.
        let count = if seed < 30_000 { 1 } else { 1 + random.below(5) };
        let conditions: Vec<Condition> = (0..count)
            .map(|_| Condition {
                comparison: Comparison::Equal,
                value: Value::Number(1.0),
                or_next: random.below(3) == 0,
                function: if count == 1 { seed % FUNCTIONS } else { random.below(FUNCTIONS) } as u16,
                parameters: [1 << random.below(32), 0].map(|number| Parameter { number, form: FormId(0), text: None }),
                parameters_are: ParametersAre::Themselves,
                subject: [Subject::Itself, Subject::Target, Subject::Reference][random.below(3) as usize],
                reference: None,
                subject_data: 0,
                link_keyword: None,
                has_flag_16: false,
                has_old_actor_values: false,
            })
            .collect();
        let mut originals: Vec<Box<Memory>> = Vec::new();
        for condition in conditions.iter().rev() {
            let mut original = Memory::new();
            original.set(0, originals.last().map_or(0, |next| next.address()));
            original.set(0x18, condition.function);
            original.set(0x20, u64::from(condition.parameters[0].number));
            original.set(0x30, u8::from(condition.or_next));
            let subject = match condition.subject {
                Subject::Target => 1_u8,
                Subject::Reference => 2,
                _ => 0,
            };
            original.set(0x31, subject);
            originals.push(original);
        }
        let people = [(); 2].map(|()| {
            let mut somebody = Memory::new();
            somebody.set(0x50, random.below(2) == 0);
            somebody
        });
        let is_alone = random.below(3) == 0;
        let places = if is_alone { [0, 0] } else { [0, 1] };
        let who =
            if is_alone && random.below(2) == 0 { [0; 2] } else { places.map(|place: usize| people[place].address()) };
        let has_graph = who[0] != 0 && places.iter().any(|&place| people[place].get(0x50));
        let mut about = Memory::new();
        about.set(0, who);
        let foresight = Foresight { entries: random.number(), asks_others: random.below(2) == 0 };
        let filter = Foreseen { entries: foresight.entries, asks_others: foresight.asks_others };
        with_scene(|scene| {
            scene.seed = seed;
            scene.labels = Default::default();
        });
        // SAFETY: the signature of `IsTrue` for what looks for idles of things.
        let theirs = unsafe {
            game.function::<Holds>(0x1_405a_c7c0)(
                &originals.last().unwrap().address(),
                &raw mut *about,
                &(&raw const filter),
            )
        };
        let mut asked = Vec::new();
        let ours = foresight.holds(&Conditions(conditions), About { is_alone, has_graph }, |condition| {
            asked.push(u32::from(condition.function));
            is_true(seed, condition.function.into())
        });
        assert_eq!(ours, theirs, "{seed}");
        assert_eq!(asked, with_scene(|scene| std::mem::take(&mut scene.labels[0])), "{seed}");
        truths[usize::from(ours)] += 1;
    }
    println!("{truths:?}");
    assert!(truths.iter().all(|&count| count > 5_000));
}
