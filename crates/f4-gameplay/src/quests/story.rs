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
    describe::{NodeOutcome, QuestOutcome, StoryNote},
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
    /// What happened, if somebody wants to know.
    notes: Option<Vec<StoryNote>>,
}

/// Whether a quest of a list has its turn now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Now,
    /// It had it, or cannot have one for this event.
    Never,
    /// Something is in the way.
    Later {
        quest: FormId,
        because: QuestOutcome,
    },
}

impl Finder<'_> {
    /// Whether the conditions of a node hold.
    fn holds(&self, node: &StoryNode, with: &Surroundings<'_>) -> bool {
        let asked = Asked { target: Some(PLAYER), event: Some(self.event), ..Asked::PLAYER };
        with.world.holds(&node.conditions.list, &asked)
    }

    fn note_node(&mut self, node: FormId, outcome: NodeOutcome, forms: &Forms) {
        if let Some(notes) = &mut self.notes {
            notes.push(StoryNote::Node { node, depth: depth(node, forms), outcome });
        }
    }

    fn note_quest(&mut self, quest: FormId, list: &Form<StoryQuests>, outcome: QuestOutcome, forms: &Forms) {
        if let Some(notes) = &mut self.notes {
            notes.push(StoryNote::Quest { quest, list: list.id, depth: depth(list.id, forms) + 1, outcome });
        }
    }
}

/// How many nodes are above a node. Those that go in a circle are counted once.
fn depth(id: FormId, forms: &Forms) -> usize {
    let mut above = BTreeSet::from([id]);
    let mut next = id;
    while let Some(parent) = node(next, forms).and_then(|(node, _)| node.parent).map(|link| link.id)
        && above.insert(parent)
    {
        next = parent;
    }
    // Events are below the one at the top of all, also if their records do not say it.
    above.len() - 1 + usize::from(forms.story_events.get(next).is_some())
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
    /// Finds the quests that begin because of an event, which has a number. Their aliases are filled.
    pub(super) fn find_quests(&mut self, number: u32, event: &Event, with: &mut Surroundings<'_>) -> Vec<FormId> {
        let Some(&top) = self.story.events.get(&event.kind.letters) else { return Vec::new() };
        let mut finder = Finder {
            event,
            visited: BTreeSet::new(),
            failed: BTreeSet::new(),
            started: BTreeMap::new(),
            found: Vec::new(),
            notes: self.story_log.is_about(event).then(|| vec![StoryNote::Begins { number, event: event.clone() }]),
        };
        self.visit_branch(top, &mut finder, with);
        if let Some(notes) = finder.notes {
            self.story_log.notes.extend(notes);
            self.story_log.notes.push(StoryNote::Ends);
        }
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

    /// Whether a node does not have as many quests yet as it can have.
    fn has_room(&self, id: FormId, node: &StoryNode) -> bool {
        node.most_quests == 0 || self.count_started(id) < node.most_quests
    }

    fn visit_branch(&mut self, id: FormId, finder: &mut Finder<'_>, with: &mut Surroundings<'_>) -> Outcome {
        let Some((record, _)) = node(id, with.forms) else { return Outcome::Nothing };
        let mut outcome = Outcome::Nothing;
        let can_enter = self.has_room(id, record) && finder.holds(record, with);
        let entered = if can_enter { NodeOutcome::Passed } else { NodeOutcome::Failed };
        finder.note_node(id, entered, with.forms);
        if can_enter {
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
        let entered = if !self.has_room(form.id, node) {
            NodeOutcome::Full
        } else if finder.holds(node, with) {
            NodeOutcome::Passed
        } else {
            NodeOutcome::Failed
        };
        finder.note_node(form.id, entered, with.forms);
        if entered == NodeOutcome::Passed
            && !self.try_quests(form, finder, with)
            && flags.contains(NodeFlags::ALL_BEFORE_REPEATING)
        {
            finder.note_node(form.id, NodeOutcome::Reset, with.forms);
            // If all had their turn, they can have another one.
            if self.forget_runs(form.id, finder, with) {
                let has_room = self.has_room(form.id, node);
                let entered = if has_room { NodeOutcome::Passed } else { NodeOutcome::Full };
                finder.note_node(form.id, entered, with.forms);
                if has_room {
                    self.try_quests(form, finder, with);
                }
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
            return (0..count).any(|place| match self.turn(form, place, finder, with) {
                Turn::Now => self.try_quest(form, place, finder, with),
                Turn::Never => false,
                Turn::Later { quest, because } => {
                    finder.note_quest(quest, form, because, with.forms);
                    false
                }
            });
        }
        let mut places: Vec<_> =
            (0..count).filter(|&place| self.turn(form, place, finder, with) == Turn::Now).collect();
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
    fn turn(&self, form: &Form<StoryQuests>, place: usize, finder: &Finder<'_>, with: &Surroundings<'_>) -> Turn {
        let Some(entry) = self.story.lists.get(&form.id).and_then(|list| list.quests.get(place)) else {
            return Turn::Never;
        };
        let quest = entry.quest;
        let Some(record) = with.forms.quests.get(quest) else { return Turn::Never };
        let flags = flags(&form.data.node);
        let is_random = flags.contains(NodeFlags::RANDOM);
        if finder.visited.contains(&quest) || is_random && finder.failed.contains(&quest) || record.is_deleted() {
            return Turn::Never;
        }
        let can_reset = entry.days_until_reset > 0.0;
        let has_run = entry.last_run > 0.0;
        let passed = with.world.days_passed() - entry.last_run;
        let because = if self.running.is_started(quest) {
            QuestOutcome::Runs
        } else if has_run && flags.contains(NodeFlags::ALL_BEFORE_REPEATING) {
            QuestOutcome::HadItsTurn
        } else if can_reset && has_run && passed < entry.days_until_reset {
            QuestOutcome::Waits { passed, needed: entry.days_until_reset }
        } else if has_run
            && self.get(quest).is_some_and(|state| state.flags.contains(QuestFlags::RUNS_ONCE))
            // In a list in any order, a quest that runs once can begin again if it can be reset.
            && !(can_reset && is_random)
        {
            QuestOutcome::RanOnce
        } else {
            return Turn::Now;
        };
        Turn::Later { quest, because }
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
        let flags = flags(&form.data.node);
        let outcome = if !with.world.holds(&record.data.event_conditions, &asked) {
            QuestOutcome::Failed
        } else if self.fill_aliases(quest, Some(finder.event), with) {
            QuestOutcome::Passed { ends_event: !flags.contains(NodeFlags::SHARES_EVENT) }
        } else {
            QuestOutcome::EmptyAlias
        };
        finder.note_quest(quest, form, outcome, with.forms);
        if let QuestOutcome::Failed | QuestOutcome::EmptyAlias = outcome {
            if flags.contains(NodeFlags::RANDOM) {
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
        *started >= form.data.quests_to_start || !flags.contains(NodeFlags::COUNTS_QUESTS)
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
