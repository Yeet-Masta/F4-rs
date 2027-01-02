//! Which graph every race gets for every weapon and every piece of furniture, for everybody with other labels.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
};

use f4_animation::library::{AnimationSet, Races, Role};
use f4_forms::{FormId, Forms, keyword::KeywordKind};
use f4_gameplay::graphs::parts::sets_of_races;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};

use super::{
    Replaced, everybody,
    original::{Address, Arena, Scrap, Text, functions},
};

/// Where a label here has its kind.
const KIND: usize = 0x104;

/// Stands for `BGSKeyword::GetIndexForTypedKeyword`, which gives no place for labels of another kind.
unsafe extern "win64" fn place_of_label(label: *const Memory, kind: u32) -> u16 {
    // SAFETY: the game gives one of our labels.
    if unsafe { (*label).get::<u32>(KIND) } == kind { 0 } else { u16::MAX }
}

/// Somebody, or something that they use: an `IKeywordFormBase`.
#[repr(C)]
struct Labeled {
    functions: *const [Address; 0x80],
    labels: Vec<Address>,
}

unsafe extern "win64" fn has(labeled: *const Labeled, label: Address, _: Address) -> bool {
    // SAFETY: the game gives one of ours.
    unsafe { &*labeled }.labels.contains(&label)
}

unsafe extern "win64" fn collect(labeled: *const Labeled, labels: *mut Scrap<Address>, _: bool) {
    // SAFETY: the game gives one of ours, and a list with room for 32.
    unsafe { (*labels).fill(&(*labeled).labels) };
}

/// The sets of all races in the game: a `BGSAnimationSubGraphDataSingleton`.
struct Original<'a> {
    game: &'a Game,
    sets: Box<Memory>,
    labels: HashMap<FormId, Box<Memory>>,
    functions: *const [Address; 0x80],
}

impl<'a> Original<'a> {
    fn new(game: &'a Game, forms: &Forms) -> Self {
        /// The one for the whole game, which the constructor replaces.
        const INSTANCE: Address = 0x1_458c_ed70;
        let sets = Memory::new();
        // SAFETY: the signature of the constructor.
        unsafe {
            let instance = game.global::<Address>(INSTANCE);
            let old = *instance;
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4003_0140)(&raw const *sets);
            *instance = old;
        }
        let label = |label: &f4_forms::Form<f4_forms::keyword::Keyword>| {
            let mut object = Memory::new();
            object.set(0x0, functions(&[]).as_ptr());
            object.set(
                KIND,
                match label.data.kind {
                    KeywordKind::AnimArchetype => 7_u32,
                    KeywordKind::AnimGender => 14,
                    _ => 0,
                },
            );
            (label.id, object)
        };
        let all = forms.races.iter().flat_map(|race| &race.data.animations.sets);
        let used: BTreeSet<_> =
            all.flat_map(|set| set.keywords.iter().chain(&set.target_keywords)).flatten().map(|link| link.id).collect();
        let labels = used.iter().filter_map(|id| forms.keywords.get(*id)).map(label).collect();
        Self { game, sets, labels, functions: functions(&[(0x8, has as *const _), (0x10, collect as *const _)]) }
    }

    /// Takes over what the record of a race says, as `TESRace::Load` does.
    fn read(&self, forms: &Forms) {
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
        let sets = self.sets.address();
        for race in &forms.races {
            let animations = &race.data.animations;
            let other = animations.shared_with.map(|other| other.id);
            if let Some(other) = other {
                // SAFETY: the signatures of `ClearSubGraphData` and `AddMatchedRace`.
                unsafe {
                    self.game.function::<unsafe extern "win64" fn(Address, u32)>(0x1_4003_0600)(sets, race.id.0);
                    let link: unsafe extern "win64" fn(Address, u32, u32) -> bool = self.game.function(0x1_4003_0420);
                    link(sets, race.id.0, other.0);
                }
            }
            let owner = other.filter(|_| animations.are_for_other).unwrap_or(race.id);
            for set in &animations.sets {
                let labels = |links: &[Option<f4_forms::Link<f4_forms::keyword::Keyword>>]| -> Vec<Address> {
                    links.iter().flatten().filter_map(|link| Some(self.labels.get(&link.id)?.address())).collect()
                };
                let (labels, targets) = (labels(&set.keywords), labels(&set.target_keywords));
                let folders = Arena::new(self.game);
                set.folders.iter().for_each(|folder| folders.add_text(self.game, folder));
                // SAFETY: the signature of `AddSubGraphData`.
                unsafe {
                    self.game.function::<Add>(0x1_4003_01e0)(
                        sets,
                        owner.0,
                        race.id.0,
                        &set.role.into(),
                        &Scrap::of(&labels),
                        &Scrap::of(&targets),
                        set.is_first_person,
                        &Text::new(self.game, &set.behavior),
                        folders.address(),
                    );
                }
            }
        }
        // SAFETY: the signature of `InitializeSubGraphData`, which sorts them when all records have been read.
        unsafe { self.game.function::<unsafe extern "win64" fn(Address)>(0x1_4003_0760)(sets) };
    }

    /// The number of the set for somebody with labels who uses something with others.
    fn find(&self, race: FormId, role: Role, is_own: bool, who: &[FormId], what: &[FormId]) -> Option<u64> {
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
        let [who, what] = [who, what].map(|labels| {
            let labels = labels.iter().filter_map(|label| Some(self.labels.get(label)?.address())).collect();
            Labeled { functions: self.functions, labels }
        });
        let what = [std::ptr::from_ref(&what)];
        let (mut id, mut behavior, folders) = (0, Text::new(self.game, ""), Arena::new(self.game));
        // SAFETY: the signature of `GetMatchedSubGraphData`.
        let is_found = unsafe {
            self.game.function::<Find>(0x1_4003_07b0)(
                self.sets.address(),
                race.0,
                &(role as u32),
                &raw const who,
                &Scrap::of(&what),
                is_own,
                &raw mut id,
                &raw mut behavior,
                folders.address(),
            )
        };
        is_found.then_some(id)
    }
}

/// The labels of some forms that make a difference for a set, each group once.
fn groups(all: impl Iterator<Item = Vec<FormId>>, sets: &[&AnimationSet<FormId>]) -> Vec<Vec<FormId>> {
    let matters: BTreeSet<_> = sets.iter().flat_map(|set| &set.target_labels).collect();
    let mut groups: Vec<Vec<FormId>> = all
        .map(|mut labels| {
            labels.retain(|label| matters.contains(label));
            labels.sort_unstable();
            labels
        })
        .collect();
    groups.push(Vec::new());
    groups.sort();
    groups.dedup();
    groups
}

#[test]
#[ignore = "needs the game and its files"]
fn every_race_gets_the_same_graph_for_every_weapon_and_furniture() {
    let forms = everybody::forms();
    let races: Races<FormId, FormId> = sets_of_races(&forms);
    let mut game = game();
    // SAFETY: the signature of the stand-in.
    let _replaced = unsafe { Replaced::new(&mut game, &[(0x1_4056_8ff0, place_of_label as *const _)]) };
    let original = Original::new(&game, &forms);
    original.read(&forms);
    let ids = |keywords: &f4_forms::keyword::Keywords| keywords.0.iter().map(|label| label.id).collect::<Vec<_>>();
    // Every seventh pair of a person and a thing, or all with the variable, which takes a minute.
    let step = if env::var_os("F4_ALL_SETS").is_some() { 1 } else { 7 };
    let mut found: BTreeMap<u32, usize> = BTreeMap::new();
    for race in &forms.races {
        let sets: Vec<_> = races.sets_of(race.id).collect();
        let things = [
            (Role::Movement, vec![Vec::new()]),
            (Role::Weapon, groups(forms.weapons.iter().map(|weapon| ids(&weapon.data.equipment.keywords)), &sets)),
            (
                Role::Furniture,
                groups(forms.furniture.iter().map(|furniture| ids(&furniture.data.activator.keywords)), &sets),
            ),
            (Role::PipBoy, vec![Vec::new()]),
        ];
        // Somebody without labels, and somebody for each set that wants some.
        let mut people: Vec<_> = sets.iter().map(|set| set.labels.clone()).collect();
        people.push(Vec::new());
        people.sort();
        people.dedup();
        for (role, things) in &things {
            let pairs = people.iter().flat_map(|who| things.iter().map(move |what| (who, what)));
            for (who, what) in pairs.skip(race.id.0 as usize % step).step_by(step) {
                for is_own in [false, true] {
                    let set =
                        races.find(race.id, *role, is_own, |label| who.contains(&label), |label| what.contains(&label));
                    let ours = set.map(|set| set.id().0);
                    let theirs = original.find(race.id, *role, is_own, who, what);
                    assert_eq!(ours, theirs, "{:?} {role:?} {is_own} {who:x?} {what:x?}", race.id);
                    *found.entry(*role as u32).or_default() += usize::from(ours.is_some());
                }
            }
        }
    }
    println!("{found:?}");
    let least = [(Role::Movement, 500), (Role::Weapon, 5000), (Role::Furniture, 1000), (Role::PipBoy, 1)];
    assert!(least.iter().all(|(role, least)| found[&(*role as u32)] >= *least), "{found:?}");
}
