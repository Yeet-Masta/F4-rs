//! Which set of animations somebody gets.

use std::{cell::RefCell, collections::HashMap, ptr};

use f4_animation::library::{AnimationSet, GraphId, LabelKind, Races, Role};
use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};

use crate::{
    original::{Address, Arena, Scrap, Text, functions},
    world::{Kinds, Label, Step, graph_files, world},
};

/// Where our labels have their kind, which the game asks another function for.
const KIND: usize = 0x100;
/// `KeywordType::kAnimArchetype` and `kAnimGender`.
const ARCHETYPE: u32 = 7;
const GENDER: u32 = 14;

/// Stands for `BGSKeyword::GetIndexForTypedKeyword`, which gives no place for labels of another kind.
unsafe extern "win64" fn place_of_label(label: *const Memory, kind: u32) -> u16 {
    // SAFETY: the game passes one of our labels.
    if unsafe { (*label).get::<u32>(KIND) } == kind { 0 } else { u16::MAX }
}

/// The game's sets of all races: a `BGSAnimationSubGraphDataSingleton`.
struct Original<'a> {
    game: &'a Game,
    sets: Box<Memory>,
    labels: HashMap<Label, Box<Memory>>,
    kind: &'a dyn Fn(Label) -> LabelKind,
    label_functions: &'static [Address; 0x80],
}

/// Somebody, or something that they use: an `IKeywordFormBase`.
#[repr(C)]
struct Labeled {
    functions: *const [Address; 0x80],
    labels: Vec<Address>,
}

unsafe extern "win64" fn has(labeled: *const Labeled, label: Address, _: Address) -> bool {
    // SAFETY: the game passes one of ours.
    unsafe { &*labeled }.labels.contains(&label)
}

unsafe extern "win64" fn collect(labeled: *const Labeled, labels: *mut Scrap<Address>, _: bool) {
    // SAFETY: the game passes one of ours, and a list with room for 32.
    unsafe { (*labels).fill(&(*labeled).labels) };
}

/// What the game has found: the number of the set, the graph, and the folders.
type Found = Option<(GraphId, String, Vec<String>)>;

impl<'a> Original<'a> {
    fn with<R>(game: &mut Game, kind: &dyn Fn(Label) -> LabelKind, action: impl FnOnce(&mut Original) -> R) -> R {
        const PLACE_OF_LABEL: usize = 0x1_4056_8ff0;
        const CREATE: usize = 0x1_4003_0140;
        /// The one for the whole game, which the constructor replaces.
        const INSTANCE: usize = 0x1_458c_ed70;
        // SAFETY: the signature of the stand-in, and that of the constructor.
        unsafe {
            game.with_replaced(PLACE_OF_LABEL, place_of_label as *const _, |game| {
                let sets = Memory::new();
                let instance = game.global::<Address>(INSTANCE);
                let old = *instance;
                game.function::<unsafe extern "win64" fn(*const Memory)>(CREATE)(&raw const *sets);
                *instance = old;
                action(&mut Original { game, sets, labels: HashMap::new(), kind, label_functions: functions(&[]) })
            })
        }
    }

    fn sets(&self) -> Address {
        ptr::from_ref(&*self.sets).expose_provenance()
    }

    fn label(&mut self, label: Label) -> Address {
        let object = self.labels.entry(label).or_insert_with(|| {
            let mut object = Memory::new();
            object.set(0, self.label_functions);
            let kind = match (self.kind)(label) {
                LabelKind::Archetype => ARCHETYPE,
                LabelKind::Gender => GENDER,
                LabelKind::Other => 0,
            };
            object.set(KIND, kind);
            object
        });
        ptr::from_ref(&**object).expose_provenance()
    }

    fn labels(&mut self, labels: &[Label]) -> Vec<Address> {
        labels.iter().map(|&label| self.label(label)).collect()
    }

    /// As `TESRace::Load` does it, which first takes away what the race had.
    fn uses(&self, race: FormId, other: FormId) {
        self.clear(race);
        // SAFETY: the signature of `AddMatchedRace`.
        unsafe {
            let link: unsafe extern "win64" fn(Address, u32, u32) -> bool = self.game.function(0x1_4003_0420);
            link(self.sets(), race.0, other.0);
        }
    }

    fn clear(&self, race: FormId) {
        // SAFETY: the signature of `ClearSubGraphData`.
        unsafe { self.game.function::<unsafe extern "win64" fn(Address, u32)>(0x1_4003_0600)(self.sets(), race.0) };
    }

    fn add(&mut self, race: FormId, from: FormId, set: &AnimationSet<Label>) -> bool {
        type Add = unsafe extern "win64" fn(
            Address,
            u32,
            u32,
            *const u32,
            *const Scrap<Address>,
            *const Scrap<Address>,
            bool,
            *const Text,
            Address,
        ) -> bool;
        let (labels, targets) = (self.labels(&set.labels), self.labels(&set.target_labels));
        let behavior = Text::new(self.game, &set.behavior);
        let folders = Arena::new(self.game);
        set.folders.iter().for_each(|folder| folders.add_text(self.game, folder));
        // SAFETY: the signature of `AddSubGraphData`.
        unsafe {
            self.game.function::<Add>(0x1_4003_01e0)(
                self.sets(),
                race.0,
                from.0,
                &(set.role as u32),
                &Scrap::of(&labels),
                &Scrap::of(&targets),
                set.is_first_person,
                &raw const behavior,
                folders.address(),
            )
        }
    }

    /// Sorts the sets, as the game does when it has read all records.
    fn finish(&self) {
        // SAFETY: the signature of `InitializeSubGraphData`.
        unsafe { self.game.function::<unsafe extern "win64" fn(Address)>(0x1_4003_0760)(self.sets()) };
    }

    /// The set for somebody with labels who uses things with labels.
    fn find(&mut self, race: FormId, role: Role, is_first_person: bool, who: &[Label], what: &[Vec<Label>]) -> Found {
        type Find = unsafe extern "win64" fn(
            Address,
            u32,
            *const u32,
            *const Labeled,
            *const Scrap<*const Labeled>,
            bool,
            *mut u64,
            *mut Text,
            Address,
        ) -> bool;
        let functions = functions_of_labeled();
        let who = Labeled { functions, labels: self.labels(who) };
        let what: Vec<_> = what.iter().map(|what| Labeled { functions, labels: self.labels(what) }).collect();
        let what: Vec<_> = what.iter().map(ptr::from_ref).collect();
        let (mut id, mut behavior, folders) = (0, Text::new(self.game, ""), Arena::new(self.game));
        // SAFETY: the signature of `GetMatchedSubGraphData`. The arena gets names.
        unsafe {
            let is_found = self.game.function::<Find>(0x1_4003_07b0)(
                self.sets(),
                race.0,
                &(role as u32),
                &raw const who,
                &Scrap::of(&what),
                is_first_person,
                &raw mut id,
                &raw mut behavior,
                folders.address(),
            );
            let folders = || folders.items::<Text>().into_iter().map(|folder| folder.read(self.game)).collect();
            is_found.then(|| (GraphId(id), behavior.read(self.game), folders()))
        }
    }

    /// Whether there is a set for somebody, and whether there is one for anybody.
    fn has(
        &mut self,
        race: FormId,
        role: Role,
        is_first_person: bool,
        who: &[Label],
        what: &[Vec<Label>],
    ) -> [bool; 2] {
        type ForSomebody = unsafe extern "win64" fn(
            Address,
            u32,
            *const u32,
            *const Labeled,
            *const Scrap<*const Labeled>,
            bool,
        ) -> bool;
        type ForAnybody = unsafe extern "win64" fn(Address, u32, *const u32, bool) -> bool;
        let functions = functions_of_labeled();
        let who = Labeled { functions, labels: self.labels(who) };
        let what: Vec<_> = what.iter().map(|what| Labeled { functions, labels: self.labels(what) }).collect();
        let what: Vec<_> = what.iter().map(ptr::from_ref).collect();
        let (sets, role) = (self.sets(), role as u32);
        // SAFETY: the signatures of both functions `HasSubgraphData`.
        unsafe {
            let for_somebody: ForSomebody = self.game.function(0x1_4003_08d0);
            let for_anybody: ForAnybody = self.game.function(0x1_4003_09c0);
            [
                for_somebody(sets, race.0, &role, &raw const who, &Scrap::of(&what), is_first_person),
                for_anybody(sets, race.0, &role, is_first_person),
            ]
        }
    }

    /// The graph and the folders of a set with this number.
    fn find_by_id(&self, race: FormId, id: GraphId) -> Found {
        type Find = unsafe extern "win64" fn(Address, u32, *const u64, *mut Text, *mut Scrap<Text>) -> bool;
        let (mut behavior, mut folders) = (Text::new(self.game, ""), Scrap::<Text>::empty());
        // SAFETY: the signature of `RetrieveSubGraphData` for a list of names.
        let is_found = unsafe {
            let find: Find = self.game.function(0x1_4003_0b50);
            find(self.sets(), race.0, &id.0, &raw mut behavior, &raw mut folders)
        };
        let folders = || folders.items().iter().map(|folder| folder.read(self.game)).collect();
        is_found.then(|| (id, behavior.read(self.game), folders()))
    }
}

fn functions_of_labeled() -> &'static [Address; 0x80] {
    thread_local! {
        static FUNCTIONS: &'static [Address; 0x80] = functions(&[(0x8, has as *const _), (0x10, collect as *const _)]);
    }
    FUNCTIONS.with(|functions| *functions)
}

const ROLES: [Role; 5] = [Role::Movement, Role::Weapon, Role::Furniture, Role::Idle, Role::PipBoy];

/// What ours finds, as the game says it. Names may be in another case.
fn ours(set: Option<&AnimationSet<Label>>) -> Found {
    set.map(|set| (set.id(), set.behavior.to_string(), set.folders.clone()))
}

fn same(ours: &Found, theirs: &Found) -> bool {
    match (ours, theirs) {
        (None, None) => true,
        (Some((id, behavior, folders)), Some((their_id, their_behavior, their_folders))) => {
            id == their_id
                && behavior.eq_ignore_ascii_case(their_behavior)
                && folders.len() == their_folders.len()
                && folders.iter().zip(their_folders).all(|(one, other)| one.eq_ignore_ascii_case(other))
        }
        _ => false,
    }
}

/// Labels of people that can change their animations: for each, those that some set wants.
fn groups_of_labels() -> Vec<Vec<Label>> {
    let world = world();
    let sets = world.steps.iter().filter_map(|step| match step {
        Step::Add(_, _, set) => Some(set),
        Step::Uses(..) => None,
    });
    let mut all: Vec<_> = sets.map(|set| set.labels.clone()).collect();
    all.sort();
    all.dedup();
    all
}

#[test]
#[ignore = "needs the game and its files"]
fn all_races_get_the_same_sets() {
    let world = world();
    let weapons: Vec<_> = world.forms.weapons.iter().collect();
    // Weapons with the same labels are the same here.
    let mut targets: Vec<Vec<Label>> = weapons
        .iter()
        .map(|weapon| weapon.data.equipment.keywords.0.iter().map(|label| label.id.0).collect())
        .collect();
    targets.push(Vec::new());
    targets.iter_mut().for_each(|labels| labels.sort_unstable());
    targets.sort();
    targets.dedup();
    let people = groups_of_labels();
    let checked = Original::with(&mut game(), &|label| world.forms.kind(label), |original| {
        for step in &world.steps {
            match step {
                Step::Uses(race, other) => original.uses(*race, *other),
                Step::Add(race, from, set) => _ = original.add(*race, *from, set),
            }
        }
        original.finish();
        let mut random = Random::new(7);
        let mut checked = [0; 2];
        for race in &world.forms.races {
            let own: Vec<Label> = race.data.keywords.0.iter().map(|label| label.id.0).collect();
            if world.races.sets_of(race.id).next().is_none() {
                assert_eq!(original.find(race.id, Role::Movement, false, &own, &[]), None, "{race:?}");
                continue;
            }
            for target in &targets {
                // All labels of the race, and those that change something for some of its people.
                let who = people[random.below(people.len() as u32) as usize].iter().chain(&own).copied();
                let who: Vec<_> = who.take(30).collect();
                let others = targets[random.below(targets.len() as u32) as usize].clone();
                let what = if random.below(4) == 0 { vec![target.clone(), others] } else { vec![target.clone()] };
                for role in ROLES {
                    for is_first_person in [false, true] {
                        let has_target = |label: Label| what.iter().any(|labels| labels.contains(&label));
                        let has = |label: Label| who.contains(&label);
                        let ours = ours(world.races.find(race.id, role, is_first_person, has, has_target));
                        let theirs = original.find(race.id, role, is_first_person, &who, &what);
                        assert!(
                            same(&ours, &theirs),
                            "{:?} {role:?} {who:x?} {what:x?}: {ours:?}, {theirs:?}",
                            race.id
                        );
                        checked[usize::from(ours.is_some())] += 1;
                    }
                }
            }
        }
        checked
    });
    println!(
        "{} races, {} kinds of weapons, {checked:?} without and with a set",
        world.forms.races.len(),
        targets.len()
    );
    assert!(checked.iter().all(|&count| count > 10_000), "{checked:?}");
}

/// The editor wrote down the files of every set, and named the list after its number.
#[test]
#[ignore = "needs the game and its files"]
fn every_set_has_a_list_of_its_files() {
    let world = world();
    let mut game = game();
    let lists = graph_files(game.behaviors(), "AnimationFileData");
    // The archives of add-ons may not be there.
    let has_files: Vec<_> = world
        .plugins
        .iter()
        .map(|name| name == "Fallout4" || data::folder().join(format!("{name} - Main.ba2")).exists())
        .collect();
    let can_be_found = |step: &&Step| matches!(step, Step::Add(_, from, _) if has_files[(from.0 >> 24) as usize]);
    let sets: Vec<_> = world.steps.iter().filter(can_be_found).collect();
    for step in &sets {
        let Step::Add(_, _, set) = step else { unreachable!("they were filtered") };
        assert!(lists.contains_key(&set.id()), "{set:?}");
    }
    let alone = sets.iter().filter(|step| matches!(step, Step::Add(_, _, set) if set.folders.len() == 1)).count();
    println!("{} sets, {alone} with one folder", sets.len());
    assert!(alone > 400 && sets.len() > 3000);
}

/// Races of other mods can do things that those of the game do not: use each other in any order, and bring sets for the
/// same labels.
#[test]
#[ignore = "needs the game's executable"]
fn made_up_races_share_their_sets_in_any_order() {
    const KINDS: [LabelKind; 6] = {
        use LabelKind::{Archetype, Gender, Other};
        [Other, Other, Other, Archetype, Gender, Gender]
    };
    let kind = |label: Label| KINDS[label as usize];
    let random = RefCell::new(Random::new(3));
    let below = |count: usize| random.borrow_mut().below(count as u32);
    let some_labels = || {
        let mut labels: Vec<Label> = (0..below(4)).map(|_| below(KINDS.len())).collect();
        let first = labels.clone();
        let mut index = 0;
        labels.retain(|label| {
            index += 1;
            !first[..index - 1].contains(label)
        });
        labels
    };
    let mut found = 0;
    for _ in 0..700 {
        Original::with(&mut game(), &kind, |original| {
            let mut races = Races::default();
            for _ in 0..below(40) + 2 {
                let (race, other) = (FormId(below(5) + 1), FormId(below(5) + 1));
                match below(8) {
                    0 => {
                        races.clear(race);
                        original.clear(race);
                    }
                    1 if race != other => {
                        races.uses(race, other);
                        original.uses(race, other);
                    }
                    _ => {
                        let set = AnimationSet {
                            behavior: Name::new(&format!("Graph{}.hkx", below(1000))),
                            role: ROLES[below(3) as usize],
                            is_first_person: below(4) == 0,
                            labels: some_labels(),
                            target_labels: some_labels(),
                            folders: (0..below(3)).map(|number| format!("Folder{number}")).collect(),
                        };
                        let is_added = original.add(other, race, &set);
                        assert_eq!(races.add(other, race, set, kind), is_added);
                    }
                }
            }
            original.finish();
            for _ in 0..40 {
                let (race, role, is_first) = (FormId(below(5) + 1), ROLES[below(3) as usize], below(4) == 0);
                let (who, what) = (some_labels(), vec![some_labels(), some_labels()]);
                let has_target = |label: Label| what.iter().any(|labels| labels.contains(&label));
                let ours = self::ours(races.find(race, role, is_first, |label| who.contains(&label), has_target));
                let theirs = original.find(race, role, is_first, &who, &what);
                assert!(same(&ours, &theirs), "{race:?} {role:?} {who:?} {what:?}: {ours:?}, {theirs:?}\n{races:#?}");
                let for_anybody = races.sets_of(race).any(|set| (set.role, set.is_first_person) == (role, is_first));
                assert_eq!(original.has(race, role, is_first, &who, &what), [ours.is_some(), for_anybody]);
                // Another race may not have it.
                if let Some((id, ..)) = ours {
                    let other = FormId(below(5) + 1);
                    let (ours, theirs) = (self::ours(races.find_by_id(other, id)), original.find_by_id(other, id));
                    assert!(same(&ours, &theirs), "{other:?} {id}: {ours:?}, {theirs:?}");
                }
                found += usize::from(ours.is_some());
            }
        });
    }
    assert!(found > 1000, "{found}");
}
