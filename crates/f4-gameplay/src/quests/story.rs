//! Which quests begin when something happens.
//!
//! The records form a tree for each kind of event. The game goes down from the top, and each node has conditions for what
//! is below it. At the bottom are lists of quests, and the first that can begin does.

use std::collections::{BTreeMap, BTreeSet};

use f4_forms::{
    Form, FormId, Forms,
    story::{StoryNode, StoryQuest, StoryQuests},
};

use super::{
    Quests, Surroundings,
    event::Event,
    flags::{NodeFlags, QuestFlags},
    world::{Asked, PLAYER},
};

/// The nodes of the story, in their order, and when their quests began.
#[derive(Clone, Debug, Default)]
pub(super) struct Story {
    /// The node at the top for each kind of event.
    events: BTreeMap<[u8; 4], FormId>,
    /// What is below a node that is no list of quests.
    below: BTreeMap<FormId, Vec<FormId>>,
    lists: BTreeMap<FormId, List>,
}

/// The quests of a node.
#[derive(Clone, Debug, Default)]
struct List {
    quests: Vec<Entry>,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    quest: FormId,
    /// After how many days it can begin again. 0 if that does not matter.
    days_until_reset: f32,
    /// On which day it began last, or 0.
    last_run: f32,
}

/// What came out of a node or a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// A quest begins, and nothing else has to be looked at.
    Found,
    /// Go on with the next one.
    Nothing,
}

/// What is known while the story looks for quests for one event.
struct Finder<'e> {
    event: &'e Event,
    /// Nodes and quests that had their turn.
    visited: BTreeSet<FormId>,
    /// Quests of lists in any order whose conditions do not hold, or whose aliases cannot be filled.
    failed: BTreeSet<FormId>,
    /// How many quests of a list begin.
    started: BTreeMap<FormId, u32>,
    found: Vec<FormId>,
}

fn flags(node: &StoryNode) -> NodeFlags {
    NodeFlags::from_bits_retain(node.flags)
}

/// What a node of any kind has, and whether a plugin took it out of the game.
fn node(id: FormId, forms: &Forms) -> Option<(&StoryNode, bool)> {
    let branch = forms.story_branches.get(id).map(|form| (&form.data.node, form.is_deleted()));
    let list = || forms.story_quests.get(id).map(|form| (&form.data.node, form.is_deleted()));
    let event = || forms.story_events.get(id).map(|form| (&form.data.node, form.is_deleted()));
    branch.or_else(list).or_else(event)
}

impl Story {
    pub fn new(forms: &Forms) -> Self {
        let mut story = Self::default();
        let mut placed = BTreeSet::new();
        let branches = forms.story_branches.iter().map(|form| form.id);
        for id in branches.chain(forms.story_quests.iter().map(|form| form.id)) {
            story.place(id, forms, &mut placed);
        }
        for event in forms.story_events.iter() {
            story.events.insert(event.data.event, event.id);
        }
        story.lists = forms.story_quests.iter().map(|form| (form.id, List::new(form, forms))).collect();
        story
    }

    /// Puts a node behind the one that it says comes before it, or at the end.
    fn place(&mut self, id: FormId, forms: &Forms, placed: &mut BTreeSet<FormId>) {
        if !placed.insert(id) || forms.story_events.get(id).is_some() {
            return;
        }
        let Some((record, _)) = node(id, forms) else { return };
        let (parent, previous) = (record.parent.map(|link| link.id), record.previous.map(|link| link.id));
        for other in parent.into_iter().chain(previous) {
            self.place(other, forms, placed);
        }
        let Some(parent) = parent.filter(|&parent| forms.story_quests.get(parent).is_none()) else { return };
        if node(parent, forms).is_none() {
            return;
        }
        let siblings = self.below.entry(parent).or_default();
        let before = previous.and_then(|previous| siblings.iter().position(|&sibling| sibling == previous));
        siblings.insert(before.map_or(siblings.len(), |before| before + 1), id);
    }
}

impl List {
    fn new(form: &Form<StoryQuests>, forms: &Forms) -> Self {
        let mut quests: Vec<Entry> = Vec::new();
        for quest in &form.data.quests {
            let Some(id) = quest.quest.map(|link| link.id).filter(|&id| forms.quests.get(id).is_some()) else {
                continue;
            };
            let days_until_reset = days_until_reset(quest, &form.data);
            match quests.iter_mut().find(|known| known.quest == id) {
                // What is said last about a quest counts.
                Some(known) => known.days_until_reset = days_until_reset,
                None => quests.push(Entry { quest: id, days_until_reset, last_run: 0.0 }),
            }
        }
        Self { quests }
    }
}

/// After how many days a quest can begin again.
///
/// The original divides the hours of a quest by 24 twice, so that a day is an hour. What the list says for all of its
/// quests is right.
fn days_until_reset(quest: &StoryQuest, list: &StoryQuests) -> f32 {
    const DAYS_PER_HOUR: f32 = 1.0 / 24.0;

    let own = quest.hours_until_reset.map_or(0.0, |hours| if hours > 0.0 { hours * DAYS_PER_HOUR } else { hours });
    let hours = if own == 0.0 { list.hours_until_reset.unwrap_or(0.0) } else { own };
    hours * DAYS_PER_HOUR
}

impl Quests {
    /// Finds the quests that begin because of an event. Their aliases are filled.
    pub(super) fn find_quests(&mut self, event: &Event, with: &mut Surroundings<'_>) -> Vec<FormId> {
        let Some(&top) = self.story.events.get(&event.kind.letters) else { return Vec::new() };
        let mut finder = Finder {
            event,
            visited: BTreeSet::new(),
            failed: BTreeSet::new(),
            started: BTreeMap::new(),
            found: Vec::new(),
        };
        self.visit_branch(top, &mut finder, with);
        finder.found
    }

    fn visit(&mut self, id: FormId, finder: &mut Finder<'_>, with: &mut Surroundings<'_>) -> Outcome {
        match with.forms.story_quests.get(id) {
            Some(list) => self.visit_list(list, finder, with),
            None => self.visit_branch(id, finder, with),
        }
    }

    /// How many quests below a node go on, begin or end.
    fn count_started(&self, id: FormId) -> u32 {
        let Some(list) = self.story.lists.get(&id) else {
            return self.story.below.get(&id).into_iter().flatten().map(|&below| self.count_started(below)).sum();
        };
        list.quests.iter().filter(|entry| self.running.is_started(entry.quest)).count() as u32
    }

    fn can_enter(&self, id: FormId, node: &StoryNode, finder: &Finder<'_>, with: &Surroundings<'_>) -> bool {
        let has_room = node.most_quests == 0 || self.count_started(id) < node.most_quests;
        let asked = Asked { target: Some(PLAYER), event: Some(finder.event), ..Asked::PLAYER };
        has_room && with.world.holds(&node.conditions.list, &asked)
    }

    fn visit_branch(&mut self, id: FormId, finder: &mut Finder<'_>, with: &mut Surroundings<'_>) -> Outcome {
        let Some((record, _)) = node(id, with.forms) else { return Outcome::Nothing };
        let mut outcome = Outcome::Nothing;
        if self.can_enter(id, record, finder, with) {
            let is_gone = |id| node(id, with.forms).is_none_or(|(_, is_deleted)| is_deleted);
            let mut below = self.story.below.get(&id).cloned().unwrap_or_default();
            below.retain(|&below| !is_gone(below));
            if flags(record).contains(NodeFlags::RANDOM) {
                below.retain(|below| !finder.visited.contains(below));
                while outcome == Outcome::Nothing && !below.is_empty() {
                    let place = with.random.integer_between(0, below.len() as i32);
                    let next = below.remove(usize::try_from(place).unwrap_or(0));
                    outcome = self.visit(next, finder, with);
                }
            } else {
                for next in below {
                    if outcome == Outcome::Nothing && !finder.visited.contains(&next) {
                        outcome = self.visit(next, finder, with);
                    }
                }
            }
        }
        finder.visited.insert(id);
        outcome
    }

    fn visit_list(
        &mut self,
        form: &Form<StoryQuests>,
        finder: &mut Finder<'_>,
        with: &mut Surroundings<'_>,
    ) -> Outcome {
        let node = &form.data.node;
        let flags = flags(node);
        if self.can_enter(form.id, node, finder, with) {
            let is_done = self.try_quests(form, finder, with);
            // If all had their turn, they can have another one.
            if !is_done
                && flags.contains(NodeFlags::ALL_BEFORE_REPEATING)
                && self.forget_runs(form.id, finder, with)
                && (node.most_quests == 0 || self.count_started(form.id) < node.most_quests)
            {
                self.try_quests(form, finder, with);
            }
        }
        finder.visited.insert(form.id);
        let found_any = finder.started.contains_key(&form.id);
        if found_any && !flags.contains(NodeFlags::SHARES_EVENT) { Outcome::Found } else { Outcome::Nothing }
    }

    /// Tries the quests of a list, and says whether enough of them begin.
    fn try_quests(&mut self, form: &Form<StoryQuests>, finder: &mut Finder<'_>, with: &mut Surroundings<'_>) -> bool {
        let count = self.story.lists.get(&form.id).map_or(0, |list| list.quests.len());
        if !flags(&form.data.node).contains(NodeFlags::RANDOM) {
            return (0..count)
                .any(|place| self.can_try(form, place, finder, with) && self.try_quest(form, place, finder, with));
        }
        let mut places: Vec<_> = (0..count).filter(|&place| self.can_try(form, place, finder, with)).collect();
        while !places.is_empty() {
            let drawn = with.random.integer_between(0, places.len() as i32);
            let place = places.remove(usize::try_from(drawn).unwrap_or(0));
            if self.try_quest(form, place, finder, with) {
                return true;
            }
        }
        false
    }

    /// Whether a quest of a list has its turn.
    fn can_try(&self, form: &Form<StoryQuests>, place: usize, finder: &Finder<'_>, with: &Surroundings<'_>) -> bool {
        let Some(entry) = self.story.lists.get(&form.id).and_then(|list| list.quests.get(place)) else { return false };
        let Some(quest) = with.forms.quests.get(entry.quest) else { return false };
        let flags = flags(&form.data.node);
        let can_reset = entry.days_until_reset > 0.0;
        let has_run = entry.last_run > 0.0;
        let waits = can_reset && has_run && with.world.days_passed() - entry.last_run < entry.days_until_reset;
        // In a list in any order, a quest that runs once can begin again if it can be reset.
        let is_used_up = has_run
            && self.get(entry.quest).is_some_and(|state| state.flags.contains(QuestFlags::RUNS_ONCE))
            && !(can_reset && flags.contains(NodeFlags::RANDOM));
        let had_its_turn = has_run && flags.contains(NodeFlags::ALL_BEFORE_REPEATING);
        !finder.visited.contains(&entry.quest)
            && !(flags.contains(NodeFlags::RANDOM) && finder.failed.contains(&entry.quest))
            && !quest.is_deleted()
            && !self.running.is_started(entry.quest)
            && !(waits || is_used_up || had_its_turn)
    }

    /// Tries one quest of a list, and says whether enough of them begin now.
    fn try_quest(
        &mut self,
        form: &Form<StoryQuests>,
        place: usize,
        finder: &mut Finder<'_>,
        with: &mut Surroundings<'_>,
    ) -> bool {
        let lists = &self.story.lists;
        let Some(quest) = lists.get(&form.id).and_then(|list| list.quests.get(place)).map(|entry| entry.quest) else {
            return false;
        };
        let Some(record) = with.forms.quests.get(quest) else { return false };
        finder.visited.insert(quest);
        let asked = Asked { target: Some(PLAYER), event: Some(finder.event), ..Asked::PLAYER };
        if !with.world.holds(&record.data.event_conditions, &asked)
            || !self.fill_aliases(quest, Some(finder.event), with)
        {
            if flags(&form.data.node).contains(NodeFlags::RANDOM) {
                finder.failed.insert(quest);
            }
            return false;
        }
        finder.found.push(quest);
        if let Some(entry) = self.story.lists.get_mut(&form.id).and_then(|list| list.quests.get_mut(place)) {
            entry.last_run = with.world.days_passed();
        }
        let started = finder.started.entry(form.id).or_default();
        *started += 1;
        *started >= form.data.quests_to_start || !flags(&form.data.node).contains(NodeFlags::COUNTS_QUESTS)
    }

    /// Lets the quests of a list have their turn again, apart from those that run only once or still have to wait. Says
    /// whether there are any.
    fn forget_runs(&mut self, list: FormId, finder: &mut Finder<'_>, with: &Surroundings<'_>) -> bool {
        let Some(list) = self.story.lists.get_mut(&list) else { return false };
        let now = with.world.days_passed();
        let mut has_any = false;
        for entry in &mut list.quests {
            let runs_once =
                self.states.get(&entry.quest).is_some_and(|state| state.flags.contains(QuestFlags::RUNS_ONCE));
            let can_reset = entry.days_until_reset == 0.0 || now - entry.last_run >= entry.days_until_reset;
            if entry.last_run > 0.0 && !runs_once && can_reset {
                finder.visited.remove(&entry.quest);
                entry.last_run = 0.0;
                has_any = true;
            }
        }
        has_any
    }
}
