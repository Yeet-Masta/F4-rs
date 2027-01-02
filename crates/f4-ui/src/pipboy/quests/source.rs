//! Keeps the quests in the tree as the player knows them.

use std::ops::Range;

use f4_core::name::Name;
use f4_forms::{FormId, Forms, quest::Quest};

use super::{Journal, News, Objective, ObjectiveKey, Progress, SMALL, is_small};
use crate::pipboy::{
    data::{Entry, Group, New, Source, Tree},
    rows,
};

/// Names of values in the tree.
pub(super) mod names {
    /// The name of a quest, or the text of an objective.
    pub const TEXT: &str = "text";
    /// The name of a quest for the editor, by which the movie finds the animation for it.
    pub const MOVIE: &str = "SWFFile";
    pub const QUEST: &str = "formID";
    pub const INSTANCE: &str = "instance";
    /// Whether the player follows it.
    pub const IS_ACTIVE: &str = "active";
    /// Whether there is still something to do.
    pub const IS_ENABLED: &str = "enabled";
    pub const KIND: &str = "type";
    /// What the movie sorts quests by. Those that are in the list for longer have a higher number.
    pub const RANK: &str = "sortval";
    pub const STORY: &str = "desc";
    pub const OBJECTIVES: &str = "objectives";
    pub const IS_FAILED: &str = "failed";
    pub const IS_DONE: &str = "completed";
    /// Whether it is enough to do this objective or the one before it.
    pub const IS_ALTERNATIVE: &str = "or";
    pub const TARGET: &str = "questTargetID";
}

/// The rank of the entry for small quests, and that of the first other one.
const SMALL_RANK: u32 = u32::MAX;
const FIRST_RANK: u32 = SMALL_RANK - 1;

/// Fills [`Group::Quests`].
#[derive(Clone, Debug)]
pub struct Quests {
    /// In the order of the tree.
    listed: Vec<Listed>,
    /// The rank of the next quest.
    rank: u32,
}

/// An entry of the list.
#[derive(Clone, Debug)]
struct Listed {
    heading: Heading,
    entry: Entry,
    /// Where the objectives are in the tree.
    list: Entry,
    /// The objectives, in the same order.
    tasks: Vec<Task>,
}

/// What an entry is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heading {
    /// All small quests together.
    Small,
    /// One quest, at one of the times that it went on.
    Quest(FormId, u32),
}

#[derive(Clone, Copy, Debug)]
struct Task {
    key: ObjectiveKey,
    entry: Entry,
}

impl Heading {
    /// Where the objectives of a quest are, if there is such a quest.
    fn of(quest: FormId, instance: u32, forms: &Forms) -> Option<Self> {
        let quest = forms.quests.get(quest)?;
        Some(if is_small(&quest.data) { Self::Small } else { Self::Quest(quest.id, instance) })
    }
}

impl Default for Quests {
    fn default() -> Self {
        Self { listed: Vec::new(), rank: FIRST_RANK }
    }
}

impl Quests {
    fn place(&self, heading: Heading) -> Option<usize> {
        self.listed.iter().position(|listed| listed.heading == heading)
    }

    fn get(&mut self, heading: Heading) -> Option<&mut Listed> {
        self.listed.iter_mut().find(|listed| listed.heading == heading)
    }

    /// Adds an entry with all objectives that the journal has for it.
    fn add(&mut self, heading: Heading, tree: &mut Tree, journal: &impl Journal) {
        let object = tree.push(tree.group(Group::Quests), New::Object);
        let mut insert = |name, new: New| tree.insert(object, Name::new(name), new);
        match heading {
            Heading::Small => {
                let title = journal.forms().settings.text(Name::new("sMiscQuestName")).unwrap_or("Miscellaneous");
                insert(names::TEXT, title.into());
                insert(names::MOVIE, "".into());
                insert(names::QUEST, 0_u32.into());
                insert(names::INSTANCE, 0_u32.into());
                insert(names::IS_ACTIVE, false.into());
                insert(names::IS_ENABLED, true.into());
                insert(names::KIND, u32::from(SMALL).into());
                insert(names::RANK, SMALL_RANK.into());
                insert(names::STORY, "".into());
            }
            Heading::Quest(quest, instance) => {
                let record = journal.forms().quests.get(quest);
                let name = record.and_then(|quest| quest.name);
                let kind = record.map_or(0, |quest| quest.data.kind);
                let course = journal.course(quest);
                let is_current = course.instance == instance;
                insert(names::TEXT, journal.title(quest, instance).as_str().into());
                insert(names::MOVIE, name.as_deref().unwrap_or_default().into());
                insert(names::QUEST, quest.0.into());
                insert(names::INSTANCE, instance.into());
                insert(names::IS_ACTIVE, (course.is_followed && is_current).into());
                insert(names::IS_ENABLED, (!course.is_completed && is_current).into());
                insert(names::KIND, u32::from(kind).into());
                insert(names::RANK, self.rank.into());
                insert(names::STORY, journal.story(quest, instance).as_str().into());
                self.rank = self.rank.wrapping_sub(1);
            }
        }
        let list = insert(names::OBJECTIVES, New::List);
        let mut listed = Listed { heading, entry: object, list, tasks: Vec::new() };
        for objective in journal.objectives() {
            let ObjectiveKey { quest, instance, .. } = objective.key;
            if is_listed(&objective, journal.forms()) && Heading::of(quest, instance, journal.forms()) == Some(heading)
            {
                listed.add(&objective, tree, journal);
            }
        }
        self.listed.push(listed);
    }

    fn remove(&mut self, heading: Heading, tree: &mut Tree) {
        if let Some(place) = self.place(heading) {
            self.listed.remove(place);
            tree.remove_at(tree.group(Group::Quests), place);
        }
    }

    /// Takes over what became of an objective.
    fn take(&mut self, objective: &Objective, tree: &mut Tree, journal: &impl Journal) {
        let ObjectiveKey { quest, instance, .. } = objective.key;
        let Some(heading) = Heading::of(quest, instance, journal.forms()) else { return };
        let is_listed = is_listed(objective, journal.forms());
        let Some(listed) = self.get(heading) else {
            if is_listed {
                self.add(heading, tree, journal);
            }
            return;
        };
        match (listed.task(objective.key), is_listed) {
            (Some(place), true) => listed.tasks[place].update(objective, tree, journal),
            (None, true) => listed.add(objective, tree, journal),
            (Some(_), false) if listed.tasks.len() == 1 => self.remove(heading, tree),
            (Some(place), false) => {
                listed.tasks.remove(place);
                tree.remove_at(listed.list, place);
            }
            (None, false) => {}
        }
    }

    /// The entries of the tree that say how a quest is now.
    fn current(&self, quest: FormId, journal: &impl Journal) -> Vec<Entry> {
        let instance = journal.course(quest).instance;
        let Some(heading) = Heading::of(quest, instance, journal.forms()) else { return Vec::new() };
        let Some(listed) = self.place(heading).map(|place| &self.listed[place]) else { return Vec::new() };
        match heading {
            Heading::Quest(..) => vec![listed.entry],
            Heading::Small => {
                let is_it = |task: &&Task| (task.key.quest, task.key.instance) == (quest, instance);
                listed.tasks.iter().filter(is_it).map(|task| task.entry).collect()
            }
        }
    }
}

impl Listed {
    fn task(&self, key: ObjectiveKey) -> Option<usize> {
        self.tasks.iter().position(|task| task.key == key)
    }

    /// Adds an objective beside those of which it is enough to do one, or else at the end.
    fn add(&mut self, objective: &Objective, tree: &mut Tree, journal: &impl Journal) {
        let key = objective.key;
        let Some(quest) = journal.forms().quests.get(key.quest) else { return };
        let alternatives = &quest.data.objectives[alternatives(&quest.data, key.number)];
        let belongs_here = |other: &Task| {
            other.key.quest == key.quest && alternatives.iter().any(|objective| objective.number == other.key.number)
        };
        let mut place = self.tasks.len();
        for (index, other) in self.tasks.iter().enumerate().filter(|(_, other)| belongs_here(other)) {
            if key.number <= other.key.number {
                place = index;
                break;
            }
            place = index + 1;
        }
        let is_alternative = place.checked_sub(1).is_some_and(|before| belongs_here(&self.tasks[before]));
        let entry = tree.insert_at(self.list, place, New::Object);
        let task = Task { key, entry };
        task.fill(objective, is_alternative, tree, journal);
        self.tasks.insert(place, task);
        if !is_alternative && let Some(next) = self.tasks.get(place + 1) {
            rows::set(tree, next.entry, names::IS_ALTERNATIVE, true);
        }
    }
}

impl Task {
    fn fill(&self, objective: &Objective, is_alternative: bool, tree: &mut Tree, journal: &impl Journal) {
        let ObjectiveKey { quest, instance, .. } = self.key;
        let course = journal.course(quest);
        let can_be_done = is_enabled(objective, journal) && course.is_running;
        let mut insert = |name, new: New| tree.insert(self.entry, Name::new(name), new);
        insert(names::TEXT, journal.task(self.key).as_str().into());
        insert(names::IS_ENABLED, can_be_done.into());
        insert(names::IS_FAILED, (objective.progress == Progress::Failed).into());
        insert(names::IS_DONE, (objective.progress == Progress::Done).into());
        insert(names::IS_ALTERNATIVE, is_alternative.into());
        if self.is_small(journal) {
            insert(names::IS_ACTIVE, (course.is_followed && course.instance == instance).into());
            insert(names::QUEST, quest.0.into());
            insert(names::INSTANCE, instance.into());
        }
        if let Some(target) = target(objective, journal) {
            insert(names::TARGET, target.into());
        }
    }

    fn update(&self, objective: &Objective, tree: &mut Tree, journal: &impl Journal) {
        rows::set(tree, self.entry, names::TEXT, journal.task(self.key).as_str());
        // Whether the quest goes on does not matter here, unlike for an objective that is new.
        rows::set(tree, self.entry, names::IS_ENABLED, is_enabled(objective, journal));
        rows::set(tree, self.entry, names::IS_FAILED, objective.progress == Progress::Failed);
        rows::set(tree, self.entry, names::IS_DONE, objective.progress == Progress::Done);
        if self.is_small(journal) {
            let course = journal.course(self.key.quest);
            let is_active = course.is_followed && course.instance == self.key.instance;
            rows::set(tree, self.entry, names::IS_ACTIVE, is_active);
        }
        let name = Name::new(names::TARGET);
        match (target(objective, journal), tree.member(self.entry, name)) {
            (Some(target), Some(entry)) => tree.set(entry, target),
            (Some(target), None) => {
                tree.insert(self.entry, name, target);
            }
            (None, _) => tree.remove(self.entry, name),
        }
    }

    fn is_small(&self, journal: &impl Journal) -> bool {
        journal.forms().quests.get(self.key.quest).is_some_and(|quest| is_small(&quest.data))
    }
}

/// Whether the page shows an objective. Of small quests, it only shows what is still to do.
fn is_listed(objective: &Objective, forms: &Forms) -> bool {
    let is_small = forms.quests.get(objective.key.quest).is_some_and(|quest| is_small(&quest.data));
    objective.is_displayed && (!is_small || objective.progress == Progress::Open)
}

fn is_enabled(objective: &Objective, journal: &impl Journal) -> bool {
    objective.progress != Progress::Done && !journal.course(objective.key.quest).is_completed
}

/// What the map shows for an objective: the first thing that it leads to and that has a marker.
fn target(objective: &Objective, journal: &impl Journal) -> Option<i32> {
    if objective.progress != Progress::Open {
        return None;
    }
    let markers = journal.targets(objective.key).into_iter();
    let marker = markers.filter_map(|target| journal.marker(target, journal.shares_room(target))).next()?;
    Some(marker.0.cast_signed())
}

/// The places in the record of an objective and of those of which it is enough to do one together with it.
fn alternatives(quest: &Quest, number: u16) -> Range<usize> {
    /// The flag of an objective that one can do in the place of the one before it.
    const OR_PREVIOUS: u32 = 1;
    let objectives = &quest.objectives;
    let Some(place) = objectives.iter().position(|objective| objective.number == number) else { return 0..0 };
    let belongs_to_previous = |place: &usize| objectives[*place].flags & OR_PREVIOUS != 0;
    let start = (1..=place).rev().find(|place| !belongs_to_previous(place)).unwrap_or(0);
    let end = (place + 1..objectives.len()).find(|place| !belongs_to_previous(place)).unwrap_or(objectives.len());
    start..end
}

impl<E: Journal> Source<E> for Quests {
    fn group(&self) -> Group {
        Group::Quests
    }

    fn fill(&mut self, tree: &mut Tree, journal: &E, _: bool) {
        let mut has_small = false;
        for objective in journal.objectives() {
            let ObjectiveKey { quest, instance, .. } = objective.key;
            let Some(heading) = Heading::of(quest, instance, journal.forms()) else { continue };
            if !is_listed(&objective, journal.forms()) {
                continue;
            }
            match heading {
                Heading::Small => has_small = true,
                Heading::Quest(..) if self.place(heading).is_none() => self.add(heading, tree, journal),
                Heading::Quest(..) => {}
            }
        }
        if has_small {
            self.add(Heading::Small, tree, journal);
        }
    }

    fn update(&mut self, tree: &mut Tree, journal: &E) {
        let find = |key| journal.objectives().into_iter().find(|objective| objective.key == key);
        for news in journal.quest_news() {
            match *news {
                News::Objective(key) => {
                    if let Some(objective) = find(key) {
                        self.take(&objective, tree, journal);
                    }
                }
                News::Targets(key) => {
                    let heading = Heading::of(key.quest, key.instance, journal.forms());
                    let Some(listed) = heading.and_then(|heading| self.get(heading)) else { continue };
                    let target = find(key).and_then(|objective| target(&objective, journal));
                    // The original does this to all objectives of the entry, also to those that lead elsewhere.
                    for task in &listed.tasks {
                        let name = Name::new(names::TARGET);
                        if let Some(target) = target {
                            tree.insert(task.entry, name, target);
                        } else {
                            tree.remove(task.entry, name);
                        }
                    }
                }
                News::Dropped { quest, instance } => {
                    if let Some(heading) = Heading::of(quest, instance, journal.forms()) {
                        self.remove(heading, tree);
                    }
                }
                News::Followed(quest) => {
                    let is_followed = journal.course(quest).is_followed;
                    for entry in self.current(quest, journal) {
                        rows::set(tree, entry, names::IS_ACTIVE, is_followed);
                    }
                }
                News::Completed(quest) => {
                    if journal.course(quest).is_completed {
                        for entry in self.current(quest, journal) {
                            rows::set(tree, entry, names::IS_ENABLED, false);
                        }
                    }
                }
                News::Story(quest) => {
                    let instance = journal.course(quest).instance;
                    if let Some(listed) = self.get(Heading::Quest(quest, instance)) {
                        rows::set(tree, listed.entry, names::STORY, journal.story(quest, instance).as_str());
                    }
                }
            }
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}
