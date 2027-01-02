//! A made-up world that both the game and the port ask the same questions.

use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_forms::{FormId, condition::Conditions, message::Message};
use f4_gameplay::quests::world::{Asked, Creation, PLAYER, Search, Status, World};

/// What is true in the made-up world.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Conditions hold or not by this number.
    pub seed: u32,
    /// Of so many conditions, one does not hold.
    pub one_fails_of: u32,
    pub days: f32,
    pub references: BTreeMap<FormId, Thing>,
    /// The references in each of the lists that one can look through.
    pub lists: BTreeMap<&'static str, Vec<FormId>>,
    pub places: BTreeMap<FormId, Place>,
    pub variables: BTreeMap<FormId, f32>,
    /// Quests that are talked about.
    pub talked_about: Vec<FormId>,
}

#[derive(Clone, Debug, Default)]
pub struct Thing {
    pub status: Status,
    pub base: FormId,
    pub position: [f32; 3],
    pub place: Option<FormId>,
    pub links: Vec<FormId>,
}

#[derive(Clone, Debug, Default)]
pub struct Place {
    pub keywords: Vec<FormId>,
    pub parent: Option<FormId>,
    pub is_cleared: bool,
    pub marker: Option<FormId>,
    /// The meaning and the reference.
    pub special: Vec<(FormId, FormId)>,
    /// The person and the reference.
    pub people: Vec<(FormId, FormId)>,
}

pub static FACTS: LazyLock<Mutex<Facts>> = LazyLock::new(Mutex::default);

pub fn facts() -> MutexGuard<'static, Facts> {
    FACTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is left of conditions so that they can be told apart: the functions, and what they say about the subject.
pub type Fingerprint = Vec<(u16, u32)>;

pub fn fingerprint(conditions: &Conditions) -> Fingerprint {
    conditions.0.iter().map(|condition| (condition.function, condition.subject_data)).collect()
}

/// Whom the game or the port asks about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Question {
    pub subject: Option<FormId>,
    pub place: Option<FormId>,
    pub target: Option<FormId>,
    pub quest: Option<FormId>,
    pub has_event: bool,
}

impl Facts {
    /// Whether conditions hold. The answer is the same each time, but there is no sense in it.
    pub fn answer(&self, conditions: &Fingerprint, question: Question) -> bool {
        if conditions.is_empty() {
            return true;
        }
        let mut hash = self.seed ^ 0x811c_9dc5;
        let mut add = |number: u32| hash = (hash ^ number).wrapping_mul(0x0100_0193).rotate_left(5);
        conditions.iter().for_each(|&(function, data)| {
            add(function.into());
            add(data);
        });
        for form in [question.subject, question.place, question.target, question.quest] {
            add(form.map_or(1, |form| form.0));
        }
        add(question.has_event.into());
        !(hash >> 8).is_multiple_of(self.one_fails_of)
    }

    pub fn status(&self, reference: FormId) -> Option<Status> {
        if reference == PLAYER {
            return Some(Status::ACTOR);
        }
        self.references.get(&reference).map(|thing| thing.status)
    }
}

/// What names and the like are in the made-up world.
pub mod names {
    use f4_forms::FormId;

    pub fn of_form(form: FormId, tag: &str) -> String {
        format!("form {form}{}", tag.to_ascii_lowercase())
    }

    pub fn now(reference: FormId) -> String {
        format!("now {reference}")
    }

    /// It has a tag in it itself.
    pub fn from_message(form: Option<FormId>) -> String {
        format!("<Alias.Cap=Player>'s {form:?}")
    }

    pub fn date(tag: &str, days: f32) -> String {
        format!("{} {}", tag.to_ascii_lowercase(), days.to_bits())
    }

    pub fn relationship(first: FormId, second: FormId) -> String {
        format!("{first} to {second}")
    }
}

/// The name of a list in [`Facts::lists`].
pub fn list_of(among: Search) -> &'static str {
    match among {
        Search::Loaded => "loaded",
        Search::LoadedActors => "loaded actors",
        Search::Persistent => "persistent",
        Search::Actors => "actors",
    }
}

/// Lets the port ask the made-up world.
#[derive(Clone, Debug, Default)]
pub struct Ours {
    pub created: Vec<Creation>,
    pub discarded: usize,
}

/// The number of the first thing that is made for an alias.
const FIRST_CREATED: u32 = 0xff00_0800;

impl Ours {
    /// What was made, by the number that it got, as long as it is not loaded. From then on it is in the facts.
    pub fn creation(&self, reference: FormId) -> Option<&Creation> {
        if facts().references.contains_key(&reference) {
            return None;
        }
        self.created.get(reference.0.checked_sub(FIRST_CREATED)? as usize)
    }
}

impl World for Ours {
    fn holds(&self, conditions: &Conditions, asked: &Asked<'_>) -> bool {
        // Who is made only now has another number in the game.
        let question = Question {
            subject: asked.subject.filter(|&subject| self.creation(subject).is_none()),
            place: asked.place,
            target: asked.target,
            quest: asked.quest.map(|quest| quest.0),
            has_event: asked.event.is_some(),
        };
        facts().answer(&fingerprint(conditions), question)
    }

    fn days_passed(&self) -> f32 {
        facts().days
    }

    fn global(&self, variable: FormId) -> f32 {
        facts().variables.get(&variable).copied().unwrap_or_default()
    }

    fn status(&self, reference: FormId) -> Option<Status> {
        self.creation(reference).map(|_| Status::empty()).or_else(|| facts().status(reference))
    }

    fn search(&self, among: Search) -> Vec<FormId> {
        facts().lists.get(list_of(among)).cloned().unwrap_or_default()
    }

    fn loaded_person(&self, person: FormId) -> Option<FormId> {
        let facts = facts();
        let loaded = facts.lists.get("loaded actors")?;
        let is_them = |actor: &FormId| facts.references.get(actor).is_some_and(|thing| thing.base == person);
        loaded.iter().copied().find(is_them)
    }

    fn unloaded_people(&self) -> Vec<(FormId, FormId)> {
        facts().places.values().flat_map(|place| place.people.clone()).collect()
    }

    fn special_references(&self, place: FormId, meaning: FormId) -> Vec<FormId> {
        let facts = facts();
        let special = facts.places.get(&place).map_or(&[][..], |place| &place.special);
        special.iter().filter(|special| special.0 == meaning).map(|special| special.1).collect()
    }

    fn links(&self, reference: FormId) -> Vec<FormId> {
        facts().references.get(&reference).map_or(Vec::new(), |thing| thing.links.clone())
    }

    fn linked_to(&self, reference: FormId) -> Vec<FormId> {
        let facts = facts();
        facts.references.iter().filter(|(_, thing)| thing.links.contains(&reference)).map(|(&id, _)| id).collect()
    }

    fn distance_squared(&self, from: FormId, to: FormId) -> f32 {
        let facts = facts();
        let position = |id| facts.references.get(&id).map_or([0.0; 3], |thing| thing.position);
        // As the game does: who is switched off or deleted is nowhere.
        if facts.status(to).is_some_and(|status| status.intersects(Status::DISABLED | Status::DELETED)) {
            return f32::MAX;
        }
        let [x, y, z] = std::array::from_fn(|axis| position(to)[axis] - position(from)[axis]);
        x * x + y * y + z * z
    }

    fn place_of(&self, reference: FormId) -> Option<FormId> {
        facts().references.get(&reference)?.place
    }

    fn places(&self) -> Vec<FormId> {
        facts().places.keys().copied().collect()
    }

    fn has_keyword(&self, place: FormId, keyword: FormId) -> bool {
        facts().places.get(&place).is_some_and(|place| place.keywords.contains(&keyword))
    }

    fn place_around(&self, place: FormId) -> Option<FormId> {
        facts().places.get(&place)?.parent
    }

    fn is_cleared(&self, place: FormId) -> bool {
        facts().places.get(&place).is_some_and(|place| place.is_cleared)
    }

    fn marker(&self, place: FormId) -> Option<FormId> {
        facts().places.get(&place)?.marker
    }

    fn create(&mut self, creation: &Creation) -> Option<FormId> {
        self.created.push(*creation);
        Some(FormId(FIRST_CREATED + self.created.len() as u32 - 1))
    }

    fn discard(&mut self, _: FormId) {
        self.discarded += 1;
    }

    fn is_talked_about(&self, quest: FormId) -> bool {
        facts().talked_about.contains(&quest)
    }

    fn named_form(&self, reference: FormId) -> Option<FormId> {
        facts().references.get(&reference).map(|thing| thing.base)
    }

    fn text_of(&self, form: FormId, tag: &str) -> Option<String> {
        Some(names::of_form(form, tag))
    }

    fn name_now(&self, reference: FormId) -> Option<String> {
        Some(names::now(reference))
    }

    fn name_from(&self, _: &Message, form: Option<FormId>) -> String {
        names::from_message(form)
    }

    fn date(&self, tag: &str, days: f32) -> Option<String> {
        Some(names::date(tag, days))
    }

    fn relationship(&self, first: FormId, second: FormId) -> Option<String> {
        [first, second].into_iter().all(crate::original::is_person).then(|| names::relationship(first, second))
    }
}

/// Picks one of these.
pub fn pick<T: Copy>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize]
}

/// Whether something happens that happens once in so many times.
pub fn once_in(random: &mut Random, times: u32) -> bool {
    random.below(times) == 0
}
