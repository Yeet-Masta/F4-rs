//! Which graph with which folders somebody gets.

use std::{cmp::Reverse, collections::HashMap, hash::Hash};

use f4_core::name::Name;

use super::GraphId;

/// What a set of animations is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Walking and standing around.
    Movement,
    /// A weapon in the hands.
    Weapon,
    /// A chair, a workbench and the like.
    Furniture,
    /// What people do from time to time.
    Idle,
    /// The Pip-Boy on the arm.
    PipBoy,
}

impl Role {
    /// The role with a number in records, where there is no more than these.
    pub fn from_number(number: u16) -> Option<Self> {
        [Self::Movement, Self::Weapon, Self::Furniture, Self::Idle, Self::PipBoy].get(usize::from(number)).copied()
    }
}

/// What kind of label it is, as far as the choice depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    /// How somebody moves in general, such as scared or friendly people: `AnimArchetype`.
    Archetype,
    /// Men or women: `AnimGender`.
    Gender,
    /// All others.
    Other,
}

/// A graph and the folders of its animations, for somebody with certain labels. `K` is a label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationSet<K> {
    /// The file of the behavior graph.
    pub behavior: Name,
    /// What it is for.
    pub role: Role,
    /// Whether it is for the eyes of the player.
    pub is_first_person: bool,
    /// The labels that whoever moves must have.
    pub labels: Vec<K>,
    /// The labels that what they use must have. One thing can have one and another thing the next.
    pub target_labels: Vec<K>,
    /// The folders with its animations, spelled as in the record. The first one that has an animation counts.
    pub folders: Vec<String>,
}

impl<K> AnimationSet<K> {
    /// The number by which the files in `AnimTextData` know it.
    pub fn id(&self) -> GraphId {
        GraphId::new(&self.behavior, &self.folders)
    }

    /// Where an animation of the graph can be, in the order in which one should look. This is for graphs that the editor
    /// wrote no list for; [`Clips`](super::Clips) knows it for the others.
    pub fn places_of(&self, animation: &str) -> impl Iterator<Item = String> {
        self.folders.iter().map(move |folder| format!(r"{folder}\{animation}.hkx"))
    }
}

/// A set with what decides which of several comes first.
#[derive(Clone, Debug)]
struct Entry<R, K> {
    set: AnimationSet<K>,
    /// The race whose record has it.
    from: R,
    /// Sets for a gender come after those for everybody, and those for an archetype after both.
    rank: u8,
}

/// The sets of animations of all races. `R` is a race, `K` a label.
///
/// Races come in the order in which their records are read: first [`uses`](Self::uses), if the record names another race, then
/// [`add`](Self::add) for each set of the record.
#[derive(Clone, Debug)]
pub struct Races<R, K> {
    /// The race whose sets somebody uses, for each that has any. Mostly it is the same one.
    owners: HashMap<R, R>,
    /// The sets by the race that owns them, those that are tried first at the start.
    sets: HashMap<R, Vec<Entry<R, K>>>,
}

impl<R, K> Default for Races<R, K> {
    fn default() -> Self {
        Self { owners: HashMap::new(), sets: HashMap::new() }
    }
}

impl<R: Copy + Eq + Hash, K: Copy + Eq> Races<R, K> {
    /// Lets `race` use the sets of another one, and forgets what its record brought before.
    ///
    /// With `SRAC` in a record, the sets that follow are added for `race` itself and so ignored. With `SADD`, they are added
    /// for the other race: both then have them.
    pub fn uses(&mut self, race: R, other: R) {
        self.clear(race);
        self.owners.insert(race, self.owner(other));
    }

    /// Takes away everything that the record of a race has brought.
    pub fn clear(&mut self, race: R) {
        let Some(owner) = self.owners.remove(&race) else { return };
        if !self.owners.values().any(|used| *used == owner) {
            self.sets.remove(&owner);
        } else if let Some(sets) = self.sets.get_mut(&owner) {
            sets.retain(|entry| entry.from != race);
        }
    }

    /// Adds a set for `race`, which the record of the race `from` has. `kind` says what kind of label one is.
    ///
    /// Returns whether it was added. It is not if there is one for the same labels already, if it is for furniture but does
    /// not say for which, or if the race uses the sets of another one.
    pub fn add(&mut self, race: R, from: R, set: AnimationSet<K>, kind: impl Fn(K) -> LabelKind) -> bool {
        if self.owner(race) != race {
            return false;
        }
        self.owners.insert(race, race);
        if set.role == Role::Furniture && set.target_labels.is_empty() {
            return false;
        }
        let sets = self.sets.entry(race).or_default();
        let is_known = sets.iter().any(|Entry { set: known, .. }| {
            (known.role, known.is_first_person) == (set.role, set.is_first_person)
                && are_same(&set.labels, &known.labels)
                && are_same(&set.target_labels, &known.target_labels)
        });
        if is_known {
            return false;
        }
        let rank = set.labels.iter().fold(0, |rank, &label| {
            rank | match kind(label) {
                LabelKind::Archetype => 2,
                LabelKind::Gender => 1,
                LabelKind::Other => 0,
            }
        });
        let entry = Entry { set, from, rank };
        let place = sets.partition_point(|other| other.order() <= entry.order());
        sets.insert(place, entry);
        true
    }

    /// The set for somebody of a race. `has` says whether they have a label, `target_has` whether anything that they use
    /// has it.
    ///
    /// The set with the most labels wins, then the one with the most labels for what they use.
    pub fn find(
        &self,
        race: R,
        role: Role,
        is_first_person: bool,
        has: impl Fn(K) -> bool,
        target_has: impl Fn(K) -> bool,
    ) -> Option<&AnimationSet<K>> {
        self.sets_of(race).find(|set| {
            (set.role, set.is_first_person) == (role, is_first_person)
                && set.labels.iter().all(|&label| has(label))
                && set.target_labels.iter().all(|&label| target_has(label))
        })
    }

    /// The set with a number, if the race has it. Saves know sets by their number.
    pub fn find_by_id(&self, race: R, id: GraphId) -> Option<&AnimationSet<K>> {
        self.sets_of(race).find(|set| set.id() == id)
    }

    /// All sets that a race has or uses, those that are tried first at the start.
    pub fn sets_of(&self, race: R) -> impl Iterator<Item = &AnimationSet<K>> {
        let sets = self.owners.get(&race).and_then(|owner| self.sets.get(owner));
        sets.into_iter().flatten().map(|entry| &entry.set)
    }

    fn owner(&self, race: R) -> R {
        self.owners.get(&race).copied().unwrap_or(race)
    }
}

impl<R, K> Entry<R, K> {
    fn order(&self) -> impl Ord + use<R, K> {
        (Reverse((self.set.labels.len(), self.set.target_labels.len())), self.rank)
    }
}

/// Whether two lists have the same labels, in any order.
fn are_same<K: Eq>(one: &[K], other: &[K]) -> bool {
    one.len() == other.len() && one.iter().all(|label| other.contains(label))
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{AnimationSet, LabelKind, Races, Role};

    const HUMAN: u32 = 1;
    const GHOUL: u32 = 2;
    const SYNTH: u32 = 3;

    /// Labels from 10 on are for archetypes, those from 20 on for genders.
    fn kind(label: u32) -> LabelKind {
        match label {
            10..20 => LabelKind::Archetype,
            20..30 => LabelKind::Gender,
            _ => LabelKind::Other,
        }
    }

    fn set(name: &str, role: Role, labels: &[u32], target_labels: &[u32]) -> AnimationSet<u32> {
        AnimationSet {
            behavior: Name::new(name),
            role,
            is_first_person: false,
            labels: labels.to_vec(),
            target_labels: target_labels.to_vec(),
            folders: vec!["Folder".to_owned(), "Other".to_owned()],
        }
    }

    fn found<'a>(races: &'a Races<u32, u32>, race: u32, role: Role, labels: &[u32], target: &[u32]) -> Option<&'a str> {
        let set = races.find(race, role, false, |label| labels.contains(&label), |label| target.contains(&label));
        set.map(|set| &*set.behavior)
    }

    #[test]
    fn the_most_labels_win() {
        let mut races = Races::default();
        for set in [
            set("plain", Role::Weapon, &[], &[]),
            set("rifle", Role::Weapon, &[], &[1]),
            set("long rifle", Role::Weapon, &[], &[1, 2]),
            set("nervous", Role::Weapon, &[10], &[]),
            set("woman", Role::Weapon, &[20], &[]),
            set("walk", Role::Movement, &[], &[]),
        ] {
            assert!(races.add(HUMAN, HUMAN, set, kind));
        }
        let weapon = |labels: &[u32], target: &[u32]| found(&races, HUMAN, Role::Weapon, labels, target);
        assert_eq!(weapon(&[], &[]), Some("plain"));
        assert_eq!(weapon(&[], &[1, 3]), Some("rifle"));
        assert_eq!(weapon(&[], &[2, 1]), Some("long rifle"));
        // A label of the person counts more than any number of labels of the weapon.
        assert_eq!(weapon(&[10], &[1, 2]), Some("nervous"));
        assert_eq!(weapon(&[10, 20], &[]), Some("woman"));
        assert_eq!(found(&races, HUMAN, Role::Movement, &[10], &[]), Some("walk"));
        assert_eq!(found(&races, HUMAN, Role::Idle, &[], &[]), None);
        assert!(races.find(HUMAN, Role::Weapon, true, |_| true, |_| true).is_none());
    }

    #[test]
    fn the_first_set_for_the_same_labels_stays() {
        let mut races = Races::default();
        assert!(races.add(HUMAN, HUMAN, set("first", Role::Weapon, &[1, 2], &[]), kind));
        assert!(!races.add(HUMAN, HUMAN, set("second", Role::Weapon, &[2, 1], &[]), kind));
        assert!(races.add(HUMAN, HUMAN, set("third", Role::Movement, &[2, 1], &[]), kind));
        assert_eq!(found(&races, HUMAN, Role::Weapon, &[1, 2], &[]), Some("first"));
        assert!(!races.add(HUMAN, HUMAN, set("chair", Role::Furniture, &[1], &[]), kind));
        assert!(races.add(HUMAN, HUMAN, set("chair", Role::Furniture, &[], &[1]), kind));
    }

    #[test]
    fn races_share_their_sets() {
        let mut races = Races::default();
        races.uses(GHOUL, HUMAN);
        assert!(races.add(HUMAN, HUMAN, set("human", Role::Movement, &[], &[]), kind));
        assert!(!races.add(GHOUL, GHOUL, set("ghoul", Role::Movement, &[5], &[]), kind), "it uses those of others");
        races.uses(SYNTH, GHOUL);
        assert!(races.add(HUMAN, SYNTH, set("synth", Role::Movement, &[3], &[]), kind));
        for race in [HUMAN, GHOUL, SYNTH] {
            assert_eq!(found(&races, race, Role::Movement, &[3, 5], &[]), Some("synth"));
            assert_eq!(found(&races, race, Role::Movement, &[], &[]), Some("human"));
        }
        races.clear(SYNTH);
        assert_eq!(races.sets_of(SYNTH).count(), 0);
        assert_eq!(
            found(&races, GHOUL, Role::Movement, &[3], &[]),
            Some("human"),
            "a race takes along what it brought"
        );
        races.clear(HUMAN);
        races.clear(GHOUL);
        races.uses(GHOUL, HUMAN);
        assert_eq!(races.sets_of(GHOUL).count(), 0);
    }

    #[test]
    fn sets_have_numbers_and_places() {
        let mut races = Races::default();
        let walk = set("walk", Role::Movement, &[], &[]);
        races.add(HUMAN, HUMAN, walk.clone(), kind);
        assert_eq!(races.find_by_id(HUMAN, walk.id()), Some(&walk));
        assert_eq!(races.find_by_id(GHOUL, walk.id()), None);
        assert_eq!(walk.places_of("Run").collect::<Vec<_>>(), [r"Folder\Run.hkx", r"Other\Run.hkx"]);
    }

    #[test]
    fn records_have_five_roles() {
        assert_eq!(Role::from_number(1), Some(Role::Weapon));
        assert_eq!(Role::from_number(4), Some(Role::PipBoy));
        assert_eq!(Role::from_number(5), None);
    }
}
