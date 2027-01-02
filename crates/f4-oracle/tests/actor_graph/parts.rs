//! Which graphs somebody has while they get hurt, change weapons and sit down, and when one goes for another.
//!
//! The game does this with a made-up actor and its own lists. Our graph is a real one, whose parts begin and end to play. What
//! set somebody gets for their labels is answered by our code for both: `tests/clips` compares that with the game.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::c_void,
};

use f4_animation::{
    graph::{Behavior, Graph, Project},
    library::{AnimationSet, Events, GraphId, Races, Role},
};
use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::graphs::parts::{Bodies, Kind, Library, Look, Parts, View, sets_of_races};
use f4_oracle::{
    game::{Game, game},
    havok::Behaviors,
    shading::Memory,
};

use super::{
    Replaced,
    original::{Address, Scrap, field, functions},
    world::world,
};

const HUMAN: FormId = FormId(0x1_3746);

/// What somebody is and has.
#[derive(Clone, Debug, Default)]
struct Person {
    labels: Vec<FormId>,
    weapon: Vec<FormId>,
    furniture: Vec<FormId>,
}

impl Person {
    fn look(&self) -> Look<'_> {
        Look { race: HUMAN, labels: &self.labels, weapon_labels: &self.weapon }
    }
}

/// What the game's functions see.
struct Scene {
    races: Races<FormId, FormId>,
    person: Person,
    /// The graphs that have been read.
    loaded: HashSet<GraphId>,
    /// What the graphs of the actor have, with how many want it.
    held: BTreeMap<(Address, u64), u32>,
    /// The set that was found last.
    found: u64,
    /// The stance that somebody was given last.
    stance: u64,
    manager: Address,
    race: Address,
    furniture: Address,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| action(scene.as_mut().expect("there is a scene")))
}

/// Stands for `GetMatchedSubGraphData`.
unsafe extern "win64" fn find_set(
    _: Address,
    _race: u32,
    role: *const u32,
    _who: Address,
    _what: Address,
    is_own: bool,
    id: *mut u64,
    _name: Address,
    _folders: Address,
) -> bool {
    // SAFETY: the game gives the number of a role.
    let role = Role::from_number(unsafe { *role } as u16).expect("a role");
    let found = scene(|scene| {
        let person = &scene.person;
        let target: &[FormId] = match role {
            Role::Weapon => &person.weapon,
            Role::Furniture => &person.furniture,
            _ => &[],
        };
        let has = |label| person.labels.contains(&label);
        let set = scene.races.find(HUMAN, role, is_own, has, |label| target.contains(&label))?;
        scene.found = set.id().0;
        Some(scene.found)
    });
    found.is_some_and(|found| {
        // SAFETY: the game gives a place for the number.
        unsafe { *id = found };
        true
    })
}

/// Stands for `BSBehaviorGraphSwapSingleton::InitializeSubGraph`. A handle is a number with all bits turned round.
unsafe extern "win64" fn add(
    _: Address,
    graph: Address,
    _name: Address,
    _folders: Address,
    _others: Address,
    _priority: Address,
    handle: *mut u64,
) -> bool {
    scene(|scene| {
        *scene.held.entry((graph, scene.found)).or_default() += 1;
        // SAFETY: the game gives a place for the handle.
        unsafe { *handle = !scene.found };
    });
    true
}

/// Stands for `ReleaseSubGraph` of the same.
unsafe extern "win64" fn remove(_: Address, graph: Address, handle: *const u64, id: *mut u64, _: bool) -> bool {
    scene(|scene| {
        // SAFETY: the game gives a handle.
        let found = unsafe { !*handle };
        let Some(count) = scene.held.get_mut(&(graph, found)) else { return false };
        *count -= 1;
        if *count == 0 {
            scene.held.remove(&(graph, found));
        }
        // SAFETY: the game gives a place for the number.
        unsafe { *id = found };
        true
    })
}

/// Stands for `IsSubGraphLoaded` of the same.
unsafe extern "win64" fn is_loaded(_: Address, graph: Address, handle: *const u64, _: Address) -> u32 {
    const UNKNOWN: u32 = 0;
    const WAITING: u32 = 1;
    const LOADED: u32 = 2;
    scene(|scene| {
        // SAFETY: the game gives a handle.
        let id = unsafe { !*handle };
        match (scene.held.contains_key(&(graph, id)), scene.loaded.contains(&GraphId(id))) {
            (false, _) => UNKNOWN,
            (true, false) => WAITING,
            (true, true) => LOADED,
        }
    })
}

unsafe extern "win64" fn set_stance(_: Address, _: Address, id: *const u64) {
    // SAFETY: the game gives the number of a graph, or 0.
    scene(|scene| scene.stance = unsafe { *id });
}

/// Stands for what gives an object for its handle. The object is furniture, or none.
unsafe extern "win64" fn furniture(_: Address, object: *mut Address) -> *mut Address {
    // SAFETY: the game gives a place for a pointer.
    unsafe { *object = scene(|scene| if scene.person.furniture.is_empty() { 0 } else { scene.furniture }) };
    object
}
unsafe extern "win64" fn furniture_behind(_: Address, object: *mut Address) -> bool {
    // SAFETY: as above.
    unsafe { *furniture(0, object) != 0 }
}
extern "win64" fn race(_: Address) -> Address {
    scene(|scene| scene.race)
}
unsafe extern "win64" fn manager(_: Address, manager: *mut Address) -> bool {
    // SAFETY: the game gives a place for a counted pointer. The count is so high that nobody ends its life.
    unsafe { *manager = scene(|scene| scene.manager) };
    true
}
extern "win64" fn nothing() -> usize {
    0
}

const REPLACED: [(Address, *const c_void); 12] = [
    (0x1_4003_07b0, find_set as *const c_void),
    (0x1_416f_3890, add as *const c_void),
    (0x1_416f_3bc0, remove as *const c_void),
    (0x1_416f_3a80, is_loaded as *const c_void),
    (0x1_40e7_24a0, set_stance as *const c_void),
    (0x1_4000_ab60, furniture_behind as *const c_void),
    (0x1_4000_ac90, furniture_behind as *const c_void),
    // Priorities, whether they move as a woman, animations that are read early, labels of weapons, and names by which idles know graphs.
    (0x1_400f_8b00, nothing as *const c_void),
    (0x1_40d7_4630, nothing as *const c_void),
    (0x1_4019_95e0, nothing as *const c_void),
    (0x1_40e8_5020, nothing as *const c_void),
    (0x1_4002_af10, nothing as *const c_void),
];

/// An actor with what the game keeps about their graphs.
struct Original<'a> {
    game: &'a Game,
    actor: Box<Memory>,
    process: Box<Memory>,
    middle_high: Box<Memory>,
    /// Lists of handles: for walking, for weapons and for furniture, each now and next, with an unused one before furniture.
    handles: Box<Memory>,
    graphs: [Box<Memory>; 2],
    /// What the objects above have addresses of.
    _others: Vec<Box<Memory>>,
}

/// A small array that has room in itself.
const IS_INSIDE: u32 = 1 << 31;
const HANDLE_LISTS: [usize; 6] = [0x0, 0x20, 0x40, 0x60, 0xa0, 0xc0];
const ID_LISTS: [usize; 4] = [0x2d0, 0x2f0, 0x310, 0x330];
const ROOTS: usize = 0x268;

/// The numbers in a small array.
fn small_list(memory: &Memory, offset: usize) -> Vec<u64> {
    const ITEMS: usize = 0x8;
    const LENGTH: usize = 0x18;
    let length = memory.get::<u32>(offset + LENGTH) as usize;
    let is_inside = memory.get::<u32>(offset) & IS_INSIDE != 0;
    let items = if is_inside { memory.address() + offset + ITEMS } else { memory.get(offset + ITEMS) };
    // SAFETY: the game keeps so many numbers there.
    (0..length).map(|index| unsafe { field(items, index * 8) }).collect()
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, count: usize) -> Self {
        const SWAPS: usize = 0x3a0;
        const INTERACTS: u32 = 0x4_0000;
        let mut others = Vec::new();
        let graphs = [(); 2].map(|()| {
            let mut graph = Memory::new();
            graph.set(SWAPS, 1_usize);
            graph
        });
        let mut list = Memory::new();
        graphs.iter().enumerate().for_each(|(index, graph)| list.set(index * 8, graph.address()));
        let mut manager = Memory::new();
        manager.set(0x0, functions(&[]).as_ptr());
        manager.set(0x8, 1_000_000_u32);
        manager.set(0x48, list.address());
        manager.set(0x50, count as u32);

        let mut handles = Memory::new();
        HANDLE_LISTS.into_iter().chain([0x80]).for_each(|offset| handles.set(offset, IS_INSIDE));
        let mut middle_high = Memory::new();
        ID_LISTS.into_iter().for_each(|offset| middle_high.set(offset, IS_INSIDE));
        middle_high.set(0x2b8, handles.address());
        middle_high.set(0x2b8 + 0x10, 7_u32);
        middle_high.set(0x3a8, 5_u32);
        let mut process = Memory::new();
        process.set(0x8, middle_high.address());

        let mut table = Box::new([nothing as *const () as Address; 0x200]);
        table[0x488 / 8] = race as *const () as Address;
        let mut actor = Memory::new();
        actor.set(0x0, Box::leak(table).as_ptr());
        actor.set(0x48, functions(&[(0x20, self::manager as *const c_void)]).as_ptr());
        actor.set(0x134, INTERACTS);
        actor.set(0x300, process.address());
        let mut race = Memory::new();
        race.set(0x14, HUMAN.0);
        let mut furniture = Memory::new();
        furniture.set(0x20, functions(&[]).as_ptr());
        furniture.set(0x28, 1_000_000_u32);
        scene(|scene| {
            (scene.manager, scene.race, scene.furniture) = (manager.address(), race.address(), furniture.address());
        });
        others.extend([list, manager, race, furniture]);
        Self { game, actor, process, middle_high, handles, graphs, _others: others }
    }

    /// Calls a function of `AIProcess` about the actor.
    ///
    /// # Safety
    ///
    /// It must take these arguments, or fewer.
    unsafe fn ask(&self, function: Address, third: Address, fourth: bool) -> bool {
        type Ask = unsafe extern "win64" fn(Address, Address, Address, bool) -> bool;
        // SAFETY: the caller vouches for it.
        unsafe { self.game.function::<Ask>(function)(self.process.address(), self.actor.address(), third, fourth) }
    }

    /// The numbers in each list, with the view that each is for.
    fn held(&self, list: usize) -> Vec<u64> {
        small_list(&self.handles, HANDLE_LISTS[list]).into_iter().map(|handle| !handle).collect()
    }

    /// The graphs as idles see them: number, whether for the own view, how many want it, and whether it plays.
    fn roots(&self) -> Vec<(u64, bool, u8, bool)> {
        let items: Address = self.middle_high.get(ROOTS);
        let length = self.middle_high.get::<u32>(ROOTS + 0x10) as usize;
        let root = |index: usize| {
            let item = items + index * 0x18;
            // SAFETY: the game keeps so many items there: a number, a name, two counts, and whether it is for the own view.
            unsafe { (field(item, 0), field(item, 0x12), field(item, 0x10), field::<u8>(item, 0x11) > 0) }
        };
        (0..length).map(root).collect()
    }

    /// The set whose folders idles come from.
    fn playing(&self, is_own: bool, with_ending: bool) -> Option<u64> {
        /// A `BGSBehaviorRootData`: two names, a number, and whether it is for the own view.
        type Item = (u64, u64, u64, bool);
        type Ask = unsafe extern "win64" fn(Address, bool, *mut Scrap<Item>, bool) -> bool;
        let mut items = Scrap::<Item>::empty();
        // SAFETY: the signature of `GetSubGraphRootData`, and the layout of what it gives is read field by field.
        unsafe { self.game.function::<Ask>(0x1_40e7_1aa0)(self.process.address(), true, &raw mut items, with_ending) };
        let numbers = items.items().iter().map(std::ptr::from_ref).map(|item| {
            // SAFETY: as above.
            unsafe { (field::<u64>(item.expose_provenance(), 0x10), field::<bool>(item.expose_provenance(), 0x18)) }
        });
        numbers.into_iter().find(|(_, own)| *own == is_own).map(|(id, _)| id)
    }
}

/// Reads the graphs that it has been allowed to.
struct Shelf<'a> {
    behaviors: Behaviors<'a>,
    read: HashMap<GraphId, Behavior>,
}

impl Library for Shelf<'_> {
    fn behavior(&mut self, set: &AnimationSet<FormId>) -> Option<Behavior> {
        if !scene(|scene| scene.loaded.contains(&set.id())) {
            return None;
        }
        let behaviors = self.behaviors;
        let load = || {
            let folders: Vec<&str> = set.folders.iter().map(String::as_str).collect();
            let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
            Behavior::load(&set.behavior, &folders, files).unwrap()
        };
        Some(self.read.entry(set.id()).or_insert_with(load).clone())
    }
}

fn pick<T: Clone>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize].clone()
}

#[test]
#[ignore = "needs the game and its files"]
fn sets_come_from_the_records_of_races() {
    let world = world();
    let races = sets_of_races(&world.forms);
    let mut count = 0;
    for race in &world.forms.races {
        let as_numbers = |set: &AnimationSet<FormId>| {
            let labels = |labels: &[FormId]| labels.iter().map(|label| label.0).collect();
            AnimationSet {
                behavior: set.behavior,
                role: set.role,
                is_first_person: set.is_first_person,
                labels: labels(&set.labels),
                target_labels: labels(&set.target_labels),
                folders: set.folders.clone(),
            }
        };
        let ours: Vec<AnimationSet<u32>> = races.sets_of(race.id).map(as_numbers).collect();
        assert!(ours.iter().eq(world.races.sets_of(race.id)), "{race:?}");
        count += ours.len();
    }
    assert!(count > 3000, "{count}");
}

/// Lets one thing happen to somebody, here and in the game.
fn do_something(
    what: usize,
    step: u32,
    person: &Person,
    (ours, bodies): (&mut Parts, &mut Bodies<'_>),
    theirs: &Original<'_>,
    about: &str,
) {
    let look = person.look();
    // SAFETY: the signatures of these functions of `AIProcess`.
    unsafe {
        match what {
            0 => {
                theirs.ask(0x1_40e3_8100, 0, false);
                theirs.ask(0x1_40e3_84c0, scene(|scene| scene.manager), false);
                let sits = (!person.furniture.is_empty()).then_some(&*person.furniture);
                ours.begin(&look, sits, bodies);
            }
            1 | 2 | 11..=20 => {
                let (kind, function) =
                    if what % 2 == 1 { (Kind::Movement, 0x1_40e3_8ba0) } else { (Kind::Weapon, 0x1_40e3_8dc0) };
                assert_eq!(ours.change(kind, &look, bodies), theirs.ask(function, 0, false), "{about}");
            }
            3 | 4 | 21..=26 => {
                let (kind, function) =
                    if what % 2 == 1 { (Kind::Movement, 0x1_40e3_8ca0) } else { (Kind::Weapon, 0x1_40e3_8ec0) };
                ours.exchange(kind, &look, bodies);
                theirs.ask(function, 0, false);
            }
            5 if !person.furniture.is_empty() => {
                ours.go_to_furniture(&look, &person.furniture, bodies);
                theirs.ask(0x1_40e3_9170, scene(|scene| scene.furniture), false);
            }
            6 if !person.furniture.is_empty() => {
                type Release = unsafe extern "win64" fn(Address, Address, bool, bool);
                let release: Release = theirs.game.function(0x1_40e3_9280);
                release(theirs.process.address(), theirs.actor.address(), true, true);
                // What loads the graph then also changes how the actor stands if there is none, so only the first
                // half is compared, and the second by what begins an interaction.
                ours.leave_furniture(bodies);
            }
            7 | 30 => {
                type Release = unsafe extern "win64" fn(Address, Address, bool, bool);
                theirs.ask(0x1_40e3_9250, 0, false);
                let release: Release = theirs.game.function(0x1_40e3_9280);
                release(theirs.process.address(), theirs.actor.address(), true, false);
                ours.use_furniture(bodies);
            }
            8 if step % 5 == 0 => {
                theirs.ask(0x1_40e3_8100, 0, false);
                ours.clear(bodies);
            }
            _ => {}
        }
    }
}

/// Everything that one can ask about the graphs of somebody has the same answer as in the game.
fn assert_same(ours: &Parts, theirs: &Original<'_>, about: &str) {
    let our_roots: Vec<_> = ours
        .roots()
        .iter()
        .map(|root| (root.set.id().0, root.view == View::Own, root.wanted as u8, root.is_playing))
        .collect();
    assert_eq!(our_roots, theirs.roots(), "{about}");
    for (role, list) in [(Role::Movement, 0), (Role::Weapon, 2), (Role::Furniture, 4)] {
        let ours: Vec<_> = ours.of(role).map(|(_, id)| id.0).collect();
        assert_eq!(ours, theirs.held(list), "{about}, {role:?}");
    }
    if let Some(stance) = ours.roots().stance() {
        assert_eq!(stance.0, scene(|scene| scene.stance), "{about}");
    }
    for (view, with_ending) in [(View::Outside, false), (View::Outside, true), (View::Own, false), (View::Own, true)] {
        let ours = ours.roots().playing(view, with_ending).map(|set| set.id().0);
        assert_eq!(ours, theirs.playing(view == View::Own, with_ending), "{about}");
    }
    // SAFETY: as above.
    unsafe {
        for (kind, list, function) in [(Kind::Movement, 1, 0x1_40e3_8b20), (Kind::Weapon, 3, 0x1_40e3_8d40)] {
            assert_eq!(ours.is_ready(kind), theirs.ask(function, 0, false), "{about}, {kind:?}");
            assert_eq!(ours.is_changing(kind), !theirs.held(list).is_empty(), "{about}, {kind:?}");
        }
        assert_eq!(ours.can_use_furniture(), theirs.ask(0x1_40e3_8aa0, 0, false), "{about}");
        assert_eq!(ours.is_complete(), theirs.ask(0x1_40e3_86a0, 0, false), "{about}");
    }
    let names = ours.roots().for_idles(View::Outside, &Events::default());
    let expected = our_roots.iter().rev().filter(|root| !root.1 && root.2 > 0).count();
    assert_eq!(names.len(), expected);
}

#[test]
#[ignore = "needs the game and its files"]
fn graphs_come_and_go_with_what_somebody_does() {
    const STEPS: u32 = 1500;
    const PROJECTS: [&str; 2] =
        [r"Actors\Character\RaiderProject.hkx", r"Actors\Character\_1stPerson\Character_FirstPersonBase.hkx"];
    let races = sets_of_races(&world().forms);
    let mut game = game();
    game.behaviors();
    // SAFETY: the signatures of the game's functions, as far as they read their arguments.
    let _replaced = unsafe { Replaced::new(&mut game, &REPLACED) };
    let behaviors = game.behaviors();
    let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
    let projects = PROJECTS.map(|path| Project::load(path, files).unwrap());
    // `Behaviors` reads files only, and has nothing of the game that the calls below change.
    let mut shelf = Shelf { behaviors, read: HashMap::new() };
    let sets: Vec<_> = races.sets_of(HUMAN).cloned().collect();
    let random = &mut Random::new(5);
    let labels_of = |random: &mut Random, role: Role, count: usize, of: fn(&AnimationSet<FormId>) -> &Vec<FormId>| {
        let of_role: Vec<_> = sets.iter().filter(|set| set.role == role && !of(set).is_empty()).collect();
        (0..count).map(|_| of(pick(random, &of_role)).clone()).collect::<Vec<_>>()
    };
    let mut people = labels_of(random, Role::Movement, 3, |set| &set.labels);
    people.push(Vec::new());
    let mut weapons = labels_of(random, Role::Weapon, 4, |set| &set.target_labels);
    weapons.push(Vec::new());
    let furniture = labels_of(random, Role::Furniture, 3, |set| &set.target_labels);

    let mut did = [0_usize; 10];
    let (mut waited, mut ended_late) = (0, 0);
    for count in [1, 2] {
        let mut graphs: Vec<_> = projects[..count].iter().map(|project| Graph::new(project, 3)).collect();
        SCENE.set(Some(Scene {
            races: races.clone(),
            person: Person { labels: people[0].clone(), weapon: weapons[0].clone(), furniture: Vec::new() },
            loaded: HashSet::new(),
            held: BTreeMap::new(),
            found: 0,
            stance: 0,
            manager: 0,
            race: 0,
            furniture: 0,
        }));
        let theirs = Original::new(shelf.behaviors.game(), count);
        let mut ours = Parts::default();
        let entrances: Vec<_> = graphs[0].events().filter(|event| event.starts_with("g_")).map(str::to_owned).collect();
        let mut was_playing = HashSet::new();
        for step in 0..STEPS {
            let what = if step == 0 { 0 } else { random.below(60) as usize };
            let person = scene(|scene| {
                match random.below(20) {
                    0 | 1 => scene.person.labels = pick(random, &people),
                    2 | 3 => scene.person.weapon = pick(random, &weapons),
                    4 if matches!(what, 0 | 5 | 6) => scene.person.furniture = Vec::new(),
                    _ if matches!(what, 0 | 5 | 6) => scene.person.furniture = pick(random, &furniture),
                    _ => {}
                }
                scene.person.clone()
            });
            let about = format!("{count} graphs, step {step}, {what}");
            let bodies = &mut Bodies { graphs: &mut graphs, races: &races, library: &mut shelf };
            do_something(what, step, &person, (&mut ours, bodies), &theirs, &about);
            did[what.min(9)] += 1;
            if random.below(3) == 0 {
                // Something that somebody wants has been read.
                let waiting: Vec<_> = scene(|scene| {
                    let wanted = scene.held.keys().map(|(_, id)| GraphId(*id));
                    wanted.filter(|id| !scene.loaded.contains(id)).collect()
                });
                if !waiting.is_empty() {
                    let id = pick(random, &waiting);
                    scene(|scene| scene.loaded.insert(id));
                }
            }
            ours.update(bodies);
            for graph in bodies.graphs.iter_mut() {
                if random.below(4) == 0 {
                    graph.send(&pick(random, &entrances));
                }
                graph.step(1.0 / 30.0);
            }
            ours.update(bodies);
            // What began and ended in our graphs does so for the game.
            let playing: HashSet<u64> =
                ours.roots().iter().filter(|root| root.is_playing).map(|root| root.set.id().0).collect();
            let numbers: Vec<u64> = theirs.roots().iter().map(|root| root.0).collect();
            for (function, from, to) in
                [(0x1_40e7_1490, &playing, &was_playing), (0x1_40e7_1580, &was_playing, &playing)]
            {
                for id in numbers.iter().filter(|id| from.contains(id) && !to.contains(id)) {
                    // SAFETY: the signature of `ActivateSubGraphIdleManagerRoot` and of its opposite.
                    unsafe { theirs.ask(function, std::ptr::from_ref(id).expose_provenance(), false) };
                }
            }
            was_playing = playing;

            assert_same(&ours, &theirs, &about);
            ended_late += ours.roots().iter().filter(|root| root.wanted == 0).count();
            waited += [Kind::Movement, Kind::Weapon]
                .into_iter()
                .filter(|&kind| ours.is_changing(kind) && !ours.is_ready(kind))
                .count();
        }
        let held = scene(|scene| scene.held.clone());
        assert!(held.keys().all(|(graph, _)| theirs.graphs.iter().any(|other| other.address() == *graph)));
    }
    assert!(did.iter().all(|&count| count > 10) && waited > 50 && ended_late > 50, "{did:?}, {waited}, {ended_late}");
}
