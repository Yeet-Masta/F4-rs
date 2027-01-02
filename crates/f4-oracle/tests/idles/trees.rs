//! The trees of idles, and what is chosen out of them.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_animation::idles::{IdleFlags, IdleTrees, Sequence, Wish};
use f4_core::{name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::Memory,
};

use crate::{
    original::{Address, Scrap, Text, field, functions, is_true, object, set_field, some},
    plugins::{Plugins, plugins},
};

/// Where a form has its flags and its number.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
/// The flag of a form that a plugin has deleted.
const IS_DELETED: u32 = 0x20;
/// The one `TESIdleManager` of the game.
const MANAGER: usize = 0x1_458d_0aa0;

/// What the stand-ins look at.
#[derive(Default)]
struct Scene {
    /// Forms by their numbers.
    forms: HashMap<u32, Address>,
    /// The actions in their order.
    actions: Vec<Address>,
    /// Makes up what conditions say.
    seed: u32,
    /// The idles whose conditions were asked about, in this order.
    asked: Vec<FormId>,
    /// Whom conditions have to be about.
    people: [Address; 2],
    /// The graphs that take the place of somebody's own.
    instead: Vec<Name>,
    /// The graph of somebody.
    own: Option<Name>,
    /// The idles that have to rest, with the time when that is over.
    resting: Vec<(Address, f32, u32)>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn scene() -> MutexGuard<'static, Option<Scene>> {
    SCENE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(scene().get_or_insert_default())
}

extern "win64" fn form_by_number(id: u32) -> Address {
    with_scene(|scene| scene.forms.get(&id).copied().unwrap_or(0))
}

extern "win64" fn nothing() {}

/// Stands for `GetFormOfTypeAtIndex`, which is asked for actions here.
extern "win64" fn action_at(_: Address, kind: u8, place: u32) -> Address {
    assert_eq!(kind, 6);
    with_scene(|scene| scene.actions.get(place as usize).copied().unwrap_or(0))
}

/// Stands for `TESCondition::IsTrue`.
unsafe extern "win64" fn conditions_hold(conditions: Address, about: *const [Address; 2]) -> bool {
    /// Where an idle has its conditions.
    const CONDITIONS: usize = 0x20;
    // SAFETY: the game passes the conditions of an idle, and a `ConditionCheckParams`.
    let (id, about) = unsafe { (field::<u32>(conditions - CONDITIONS, NUMBER), about.read()) };
    with_scene(|scene| {
        assert_eq!(about, scene.people);
        scene.asked.push(FormId(id));
        is_true(scene.seed, id)
    })
}

/// Stands for `GetBehaviorRootNameOverrides`.
unsafe extern "win64" fn graphs_instead(_: Address, graphs: *mut Scrap<Text>) -> bool {
    with_scene(|scene| {
        let names: Vec<Text> = scene.instead.iter().map(|name| Text::new(name)).collect();
        // SAFETY: the game passes a list with room for 16.
        unsafe { (*graphs).fill(&names) };
        !scene.instead.is_empty()
    })
}

/// Stands for `TESNPC::GetRootBehaviorGraphName`.
unsafe extern "win64" fn own_graph(_: Address, graph: *mut Text) -> bool {
    with_scene(|scene| {
        let Some(own) = scene.own else { return false };
        // SAFETY: the game passes a name that is empty.
        unsafe { graph.write(Text::new(&own)) };
        true
    })
}

/// Stands for `Actor::GetReplayDelayArray`: a small array whose items are elsewhere.
extern "win64" fn resting(_: Address) -> Address {
    with_scene(|scene| {
        let mut array = Memory::new();
        array.set(8, scene.resting.as_ptr());
        array.set(0x18, scene.resting.len() as u32);
        Box::leak(array).address()
    })
}

/// Stands for `CanUseIdle`: whether the graph of somebody can play an idle.
unsafe extern "win64" fn knows(_: Address, idle: Address) -> bool {
    // SAFETY: the game passes an idle, which has its number there.
    let id = unsafe { field::<u32>(idle, NUMBER) };
    with_scene(|scene| is_known(scene.seed, FormId(id)))
}

fn is_known(seed: u32, id: FormId) -> bool {
    is_true(seed.rotate_left(9), id.0)
}

/// The game with all idles in their trees.
pub struct Original {
    manager: Box<Memory>,
    somebody: Box<Memory>,
    _person: Box<Memory>,
    somebody_else: Box<Memory>,
    /// The place of each action in lists.
    actions: HashMap<FormId, (Address, u32)>,
    idles: HashMap<FormId, Address>,
}

impl Original {
    fn new(game: &mut Game, plugins: &Plugins) -> Self {
        // SAFETY: the signatures of `GetFormByNumericID`, `AddCompileIndex`, `TESCondition::InitItem`, and as above. No
        // other test of this program needs them.
        unsafe {
            game.replace(0x1_4015_2c90, form_by_number as *const _);
            game.replace(0x1_4015_49f0, nothing as *const _);
            game.replace(0x1_4072_aae0, nothing as *const _);
            game.replace(0x1_4072_b6b0, conditions_hold as *const _);
            game.replace(0x1_405b_2fa0, own_graph as *const _);
            game.replace(0x1_4011_2760, action_at as *const _);
            game.replace(0x1_40d7_14d0, resting as *const _);
            game.replace(0x1_40d7_1320, knows as *const _);
        }
        let manager = Memory::new();
        // SAFETY: the signature of its constructor.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address)>(0x1_405a_a120)(manager.address());
            *game.global::<Address>(MANAGER) = manager.address();
        }
        let mut actions = HashMap::new();
        for (place, &id) in plugins.actions.iter().enumerate() {
            let form = game.create_form(Tag(*b"AACT")).unwrap();
            let place = place as u32;
            // SAFETY: a `BGSAction` has its place there.
            unsafe { set_field(form.address, 0x28, place) };
            actions.insert(id, (form.address, place));
            with_scene(|scene| {
                scene.forms.insert(id.0, form.address);
                scene.actions.push(form.address);
            });
        }
        let idles = Self::load(game, plugins);
        // SAFETY: the signature of `InitLoadedIdles`.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(0x1_405a_a3b0)(manager.address()) };

        let mut person = object(0x2d, functions(&[]));
        person.set(NUMBER, 7);
        let mut somebody = object(0x41, functions(&[(0x4a8, graphs_instead as *const _)]));
        somebody.set(0xe0, person.address());
        let somebody_else = object(0x40, functions(&[]));
        Self { manager, somebody, _person: person, somebody_else, actions, idles }
    }

    fn load(game: &Game, plugins: &Plugins) -> HashMap<FormId, Address> {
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
        idles
    }

    /// The forms in a `NiFormArray`, by their numbers.
    fn listed(list: Address) -> Vec<Option<FormId>> {
        // SAFETY: the list has its items and their number there.
        unsafe {
            let (items, count): (Address, u32) = (field(list, 8), field(list, 0x14));
            (0..count as usize).map(|index| Self::number(field(items, index * 8))).collect()
        }
    }

    pub fn number(form: Address) -> Option<FormId> {
        // SAFETY: all forms have their number there.
        (form != 0).then(|| unsafe { field(form, NUMBER) })
    }

    /// The first idles of a graph by the places of their actions.
    fn roots(&self, game: &Game, graph: &str) -> Vec<Option<FormId>> {
        let graph = std::ffi::CString::new(graph).unwrap();
        // SAFETY: the signature of `GetIdleAnimRoot` for a name.
        let roots = unsafe {
            let find: unsafe extern "win64" fn(Address, *const std::ffi::c_char) -> Address =
                game.function(0x1_405a_ac80);
            find(self.manager.address(), graph.as_ptr())
        };
        if roots == 0 { Vec::new() } else { Self::listed(roots) }
    }

    fn below(&self, id: FormId) -> Vec<FormId> {
        // SAFETY: an idle has the address of its list there, or 0.
        let list: Address = unsafe { field(self.idles[&id], 0x30) };
        if list == 0 { Vec::new() } else { Self::listed(list).into_iter().flatten().collect() }
    }

    /// Lets somebody want something in the scene.
    fn set_scene(&self, seed: u32, wish: &Wish<'_, FormId, FormId>, own: Option<Name>) {
        with_scene(|scene| {
            scene.seed = seed;
            scene.asked.clear();
            scene.people = [self.somebody.address(), self.somebody_else.address()];
            let instead = &wish.graphs[..wish.graphs.len() - usize::from(own.is_some())];
            scene.instead = instead.to_vec();
            scene.own = own;
            scene.resting = wish.resting.iter().map(|id| (self.idles[id], 1.0, 0)).collect();
        });
    }

    /// What `GetIdleToPlay` gives, and how the sequence goes on.
    fn next(
        &self,
        game: &Game,
        sequence: Option<Sequence<FormId>>,
        action: FormId,
    ) -> (Option<FormId>, Option<Sequence<FormId>>) {
        /// Where a `BGSActionData` has the idle with steps, and which of them comes next.
        const SEQUENCE: usize = 0x40;
        const STEP: usize = 0x50;
        let mut data = Memory::new();
        data.set(8, self.somebody.address());
        data.set(0x10, self.somebody_else.address());
        data.set(0x18, self.actions[&action].0);
        if let Some(Sequence { idle, next }) = sequence {
            data.set(SEQUENCE, self.idles[&idle]);
            data.set(STEP, next as u32);
        }
        // SAFETY: the signature of `GetIdleToPlay` for a `BGSActionData`.
        let chosen = unsafe {
            let choose: unsafe extern "win64" fn(Address, *mut Memory) -> Address = game.function(0x1_405a_b070);
            choose(self.manager.address(), &raw mut *data)
        };
        let idle = Self::number(data.get(SEQUENCE));
        let sequence = idle.map(|idle| Sequence { idle, next: data.get::<u32>(STEP) as usize });
        if let Some(chosen) = Self::number(chosen) {
            // SAFETY: an idle has its event there.
            let event: Text = unsafe { field(self.idles[&chosen], 0x50) };
            assert_eq!(event, data.get(0x28), "the graph gets the event of the idle");
        }
        (Self::number(chosen), sequence)
    }

    /// What `CollectIdles` gives.
    fn all(&self, game: &Game, action: FormId) -> Vec<FormId> {
        type Collect = unsafe extern "win64" fn(Address, *mut Memory, *mut Scrap<Address>) -> bool;
        let mut data = Memory::new();
        data.set(8, self.somebody.address());
        data.set(0x10, self.somebody_else.address());
        data.set(0x18, self.actions[&action].0);
        let mut found = Scrap::empty();
        // SAFETY: the signature of `CollectIdles` for a `BGSActionData`.
        let any = unsafe {
            let collect: Collect = game.function(0x1_405a_b4d0);
            collect(self.manager.address(), &raw mut *data, &raw mut found)
        };
        assert_eq!(any, !found.items().is_empty());
        found.items().iter().filter_map(|&idle| Self::number(idle)).collect()
    }

    /// Where an idle is.
    pub fn form(&self, id: FormId) -> Address {
        self.idles[&id]
    }

    /// Where an action is.
    pub fn action(&self, id: FormId) -> Address {
        self.actions[&id].0
    }

    fn has_action(&self, game: &Game, action: FormId) -> bool {
        // SAFETY: the signature of `HasAction`.
        unsafe {
            let has: unsafe extern "win64" fn(Address, Address, Address) -> bool = game.function(0x1_405a_b380);
            has(self.manager.address(), self.somebody.address(), self.actions[&action].0)
        }
    }

    /// What `CheckConditions` says about an idle and those above it.
    fn is_possible(&self, game: &Game, id: FormId) -> bool {
        let [who, target] = [self.somebody.address(), self.somebody_else.address()];
        // SAFETY: the signature of `CheckConditions`.
        unsafe {
            let check: unsafe extern "win64" fn(Address, Address, Address, bool) -> bool = game.function(0x1_405a_9450);
            check(self.idles[&id], who, target, true)
        }
    }
}

/// The idles of a marker, as the game keeps them when it has read them: a `BGSIdleCollection`.
struct Listed {
    collection: Box<Memory>,
    _idles: Vec<Address>,
}

impl Listed {
    fn new(original: &Original, idles: &[FormId]) -> Self {
        let idles: Vec<Address> = idles.iter().map(|id| original.idles[id]).collect();
        let mut collection = Memory::new();
        collection.set(9, idles.len() as u8);
        collection.set(0x10, idles.as_ptr());
        Self { collection, _idles: idles }
    }

    fn possible(&self, game: &Game, original: &Original) -> Vec<FormId> {
        type Possible = unsafe extern "win64" fn(Address, Address, Address, *mut Scrap<Address>) -> u32;
        let mut found = Scrap::empty();
        let [who, target] = [original.somebody.address(), original.somebody_else.address()];
        // SAFETY: the signature of `GetIdlesForActor`.
        let count =
            unsafe { game.function::<Possible>(0x1_4014_0990)(self.collection.address(), who, target, &raw mut found) };
        assert_eq!(count as usize, found.items().len());
        found.items().iter().filter_map(|&idle| Original::number(idle)).collect()
    }

    fn is_any_possible(&self, game: &Game, original: &Original) -> bool {
        let [who, target] = [original.somebody.address(), original.somebody_else.address()];
        // SAFETY: the signature of `HasIdleForActor`.
        unsafe {
            let has: unsafe extern "win64" fn(Address, Address, Address) -> bool = game.function(0x1_4014_08a0);
            has(self.collection.address(), who, target)
        }
    }
}

/// Runs a test with all idles of the plugins in the trees of both.
pub fn with_both(action: impl FnOnce(&mut Game, &Original, &IdleTrees<FormId, FormId>)) {
    static ORIGINAL: Mutex<Option<Original>> = Mutex::new(None);
    let mut game = game();
    let plugins = plugins();
    let mut original = ORIGINAL.lock().unwrap_or_else(PoisonError::into_inner);
    let original = original.get_or_insert_with(|| Original::new(&mut game, plugins));
    action(&mut game, original, &plugins.trees());
}

#[test]
#[ignore = "needs the game and its files"]
fn all_trees_are_the_same() {
    with_both(|game, original, trees| {
        let plugins = plugins();
        let (mut first, mut all) = (0, 0);
        for graph in plugins.graphs() {
            let theirs = original.roots(game, &graph);
            for (id, &(_, place)) in &original.actions {
                let root = trees.root(graph, *id);
                assert_eq!(root, theirs.get(place as usize).copied().flatten(), "{graph} {id:?}");
                first += usize::from(root.is_some());
            }
        }
        for &id in original.idles.keys() {
            assert_eq!(trees.below(id), original.below(id), "{id:?}");
            all += trees.below(id).len();
        }
        println!(
            "{} idles, {} graphs, {first} trees, {all} are below others",
            original.idles.len(),
            plugins.graphs().len()
        );
        assert!(first > 1_000 && all > 2_500);
    });
}

/// Calls `check` with many wishes, the graph of who has them, and a seed for what conditions say.
fn each_wish(
    trees: &IdleTrees<FormId, FormId>,
    plugins: &Plugins,
    count: u32,
    mut check: impl FnMut(&mut Random, u32, &Wish<'_, FormId, FormId>, Option<Name>),
) {
    let graphs = plugins.graphs();
    let wishes: Vec<(Name, FormId)> = graphs
        .iter()
        .flat_map(|&graph| plugins.actions.iter().map(move |&action| (graph, action)))
        .filter(|&(graph, action)| trees.root(graph, action).is_some())
        .collect();
    let mut random = Random::new(3);
    for seed in 0..count {
        let (own, action) = wishes[random.below(wishes.len() as u32) as usize];
        let own = (random.below(20) > 0).then_some(own);
        let alike: Vec<Name> = wishes.iter().filter(|wish| wish.1 == action).map(|wish| wish.0).collect();
        let one_of = alike.len() as u32;
        let mut used = some(&mut random, &alike, one_of);
        used.truncate(12);
        // A graph that has no trees, and one that is there twice.
        if random.below(8) == 0 {
            used.push(Name::new("Nothing.hkx"));
        }
        if let (0, Some(&first)) = (random.below(8), used.first()) {
            used.push(first);
        }
        used.extend(own);
        let mut resting = Vec::new();
        if random.below(3) == 0 {
            let first = used.iter().find_map(|&graph| trees.root(graph, action));
            let mut near: Vec<FormId> = first.into_iter().collect();
            for index in 0..30 {
                near.extend(near.get(index).map_or(&[][..], |&id| trees.below(id)).to_vec());
            }
            resting = some(&mut random, &near, 3);
        }
        check(&mut random, seed, &Wish { graphs: &used, action, resting: &resting }, own);
    }
}

#[test]
#[ignore = "needs the game and its files"]
fn questions_about_trees_have_the_same_answers() {
    with_both(|game, original, trees| {
        let manager = original.manager.address();
        let actions: HashMap<_, _> = original.actions.iter().map(|(&id, &(address, _))| (address, id)).collect();
        let (mut roots, mut loose) = (0, 0);
        for graph in plugins().graphs() {
            let name = std::ffi::CString::new(&*graph).unwrap();
            // SAFETY: the signatures are those of `GetIdleAnimRoot`, `GetLooseIdleArray`, `IsRootIdle` and
            // `FindActionForRootIdle`.
            let (root, list, is_root, action) = unsafe {
                type Find = unsafe extern "win64" fn(Address, *const std::ffi::c_char) -> Address;
                type IsRoot = unsafe extern "win64" fn(Address, Address, Address) -> bool;
                type Action = unsafe extern "win64" fn(Address, Address, Address) -> Address;
                let root = game.function::<Find>(0x1_405a_ac80)(manager, name.as_ptr());
                let list = game.function::<Find>(0x1_405a_aee0)(manager, name.as_ptr());
                (root, list, game.function::<IsRoot>(0x1_405a_a550), game.function::<Action>(0x1_405a_a5e0))
            };
            let theirs: HashSet<FormId> =
                if list == 0 { HashSet::new() } else { Original::listed(list).into_iter().flatten().collect() };
            assert_eq!(trees.loose(graph), theirs, "{graph}");
            loose += theirs.len();
            // The first ones of all trees, and some of the others: the game looks through its whole list for each.
            let is_asked = |id: FormId| trees.is_root(graph, id) || id.0.is_multiple_of(16);
            for (&id, &idle) in original.idles.iter().filter(|(id, _)| is_asked(**id)) {
                // SAFETY: as above.
                let (is_root, action) = unsafe { (is_root(manager, idle, root), action(manager, idle, root)) };
                let action = actions.get(&action).copied();
                assert_eq!(trees.is_root(graph, id), is_root, "{graph} {id:?}");
                // Of several actions, the game gives the first one.
                let ours = trees.actions_of_root(graph, id);
                let ours = ours.into_iter().min_by_key(|action| original.actions[action].1);
                assert_eq!(ours, action, "{graph} {id:?}");
                roots += u32::from(action.is_some());
            }
        }
        println!("{roots} first idles, {loose} in no tree");
        assert!(roots > 100 && loose > 100);
    });
}

#[test]
#[ignore = "needs the game and its files"]
fn the_same_idle_is_chosen() {
    with_both(|game, original, trees| {
        let plugins = plugins();
        let (mut chosen, mut steps, mut nothing) = (0, 0, 0);
        let with_steps: Vec<FormId> = plugins
            .idles
            .iter()
            .map(|loaded| loaded.id)
            .filter(|&id| trees.idle(id).unwrap().flags.contains(IdleFlags::SEQUENCE))
            .collect();
        each_wish(trees, plugins, 20_000, |random, seed, wish, own| {
            let mut sequence = None;
            // Somebody can be in the middle of some steps, and behind the last one only if there is none.
            if random.below(4) == 0 {
                let idle = with_steps[random.below(with_steps.len() as u32) as usize];
                sequence = Some(Sequence { idle, next: random.below(trees.below(idle).len().max(1) as u32) as usize });
            }
            for turn in 0..3 {
                original.set_scene(seed ^ turn << 24, wish, own);
                let theirs = original.next(game, sequence, wish.action);
                let mut asked = Vec::new();
                let idle = trees.next(&mut sequence, wish, |id| {
                    asked.push(id);
                    is_true(seed ^ turn << 24, id.0)
                });
                assert_eq!((idle, sequence), theirs, "{seed} {wish:?}");
                assert_eq!(asked, with_scene(|scene| scene.asked.clone()), "{seed} {wish:?}");
                chosen += usize::from(idle.is_some());
                nothing += usize::from(idle.is_none());
                steps += usize::from(sequence.is_some());
            }
        });
        println!("{chosen} chosen, {nothing} times none, {steps} times with more steps");
        assert!(chosen > 10_000 && nothing > 3_000 && steps > 1_000);
    });
}

#[test]
#[ignore = "needs the game and its files"]
fn the_same_idles_are_possible() {
    with_both(|game, original, trees| {
        let plugins = plugins();
        let (mut found, mut at_markers) = (0, 0);
        let ids: Vec<FormId> = plugins.idles.iter().map(|loaded| loaded.id).collect();
        each_wish(trees, plugins, 5_000, |random, seed, wish, own| {
            original.set_scene(seed, wish, own);
            let ours = trees.all(wish.graphs, wish.action, |id| is_true(seed, id.0));
            assert_eq!(ours, original.all(game, wish.action), "{seed} {wish:?}");
            found += ours.len();
            assert_eq!(trees.has_action(wish.graphs, wish.action), original.has_action(game, wish.action));
            let other = plugins.actions[random.below(plugins.actions.len() as u32) as usize];
            assert_eq!(trees.has_action(wish.graphs, other), original.has_action(game, other));
            let listed: Vec<FormId> =
                (0..random.below(6)).map(|_| ids[random.below(ids.len() as u32) as usize]).collect();
            let with_event = |id: &FormId| trees.idle(*id).unwrap().event.is_some();
            let marker = Listed::new(original, &listed.iter().copied().filter(with_event).collect::<Vec<_>>());
            let knows = move |id| is_known(seed, id);
            let holds = move |id: FormId| is_true(seed, id.0);
            let ours: Vec<FormId> = trees.possible(listed.clone(), knows, holds).collect();
            assert_eq!(ours, marker.possible(game, original), "{listed:?}");
            assert_eq!(trees.is_any_possible(listed, knows, holds), marker.is_any_possible(game, original));
            at_markers += ours.len();
            let id = ids[random.below(ids.len() as u32) as usize];
            assert_eq!(trees.is_possible(id, |id| is_true(seed, id.0)), original.is_possible(game, id), "{id:?}");
        });
        println!("{found} idles, {at_markers} at markers");
        assert!(found > 10_000 && at_markers > 2_000);
    });
}

const _: () = assert!(size_of::<(Address, f32, u32)>() == 16);
