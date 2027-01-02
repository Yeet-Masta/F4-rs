//! How aliases are filled when a quest is about to begin.

use std::{cmp::Ordering, collections::BTreeSet};

use f4_forms::{
    Any, FormId, Link,
    alias::{Alias, AliasKind, Fill},
    condition::Conditions,
    quest::Quest,
};

use super::{
    Quests, State, Surroundings,
    aliases::AliasId,
    event::{Event, Member},
    flags::{AliasFlags, QuestFlags},
    state::{PLAYER_ALIAS, alias_flags, alias_place},
    without_fraction,
    world::{Asked, Creation, PLAYER, Search, Status, World},
};

/// What [`Fill::FromEvent`] has instead of letters if any reference of the event will do.
const ANY_REFERENCE: [u8; 4] = 0x7fff_ffff_u32.to_le_bytes();
/// What [`Fill::FromEvent`] has if it names nothing.
const NO_MEMBER: [u8; 4] = [0xff; 4];

/// The bit of [`Fill::Created`] that says that something is put into the other alias.
const IS_INSIDE: u32 = 1 << 31;

/// An alias that is being filled.
struct Filling<'a> {
    quests: &'a Quests,
    quest: FormId,
    record: &'a Quest,
    state: &'a State,
    alias: &'a Alias,
    flags: AliasFlags,
    event: Option<&'a Event>,
    /// What was chosen so far, for an alias for several.
    chosen: Vec<FormId>,
}

impl Quests {
    /// Chooses what the aliases of a quest stand for. If one stays empty that must not, all of them do, and this says no.
    ///
    /// A quest whose aliases are filled already stays as it is.
    pub fn fill_aliases(&mut self, quest: FormId, event: Option<&Event>, with: &mut Surroundings<'_>) -> bool {
        let Some((state, record)) = self.both(quest, with.forms) else { return false };
        if state.is_filled() || state.event.is_some() {
            return true;
        }
        let record = &record.data;
        let mut created = Vec::new();
        let is_filled = record.aliases.iter().enumerate().all(|(place, alias)| {
            let flags = alias_flags(record, alias);
            self.fill_alias(AliasId { quest, number: alias.number }, place, event, &mut created, with)
                || flags.contains(AliasFlags::OPTIONAL)
        });
        let Some(state) = self.states.get_mut(&quest) else { return false };
        if is_filled && state.has_what_others_fill(record) {
            state.event = event.cloned();
            self.reserve_all(quest, with.forms);
            return true;
        }
        state.filled.iter_mut().for_each(Vec::clear);
        state.places.clear();
        created.into_iter().for_each(|reference| with.world.discard(reference));
        false
    }

    /// Fills one alias, and says whether it stands for something now or need not yet.
    fn fill_alias(
        &mut self,
        id: AliasId,
        place: usize,
        event: Option<&Event>,
        created: &mut Vec<FormId>,
        with: &mut Surroundings<'_>,
    ) -> bool {
        let (Some(state), Some(record)) = (self.get(id.quest), with.forms.quests.get(id.quest)) else { return false };
        let (record, alias) = (&record.data, &record.data.aliases[place]);
        let flags = alias_flags(record, alias);
        let mut filling =
            Filling { quests: self, quest: id.quest, record, state, alias, flags, event, chosen: Vec::new() };
        let is_up_to_another = flags.contains(AliasFlags::FILLED_BY_ANOTHER);
        match alias.kind {
            AliasKind::References(_) => {
                if !state.filled[place].is_empty() {
                    return true;
                }
                let last = filling.find_reference(with);
                let mut chosen = filling.chosen;
                if chosen.is_empty() {
                    chosen.extend(last.filter(|&last| with.world.status(last).is_some()));
                }
                if matches!(alias.fill, Fill::Created { .. }) {
                    created.extend(&chosen);
                }
                let is_filled = !chosen.is_empty();
                if let Some(state) = self.states.get_mut(&id.quest) {
                    state.filled[place] = chosen;
                }
                is_filled
            }
            AliasKind::Reference if is_up_to_another || !state.filled[place].is_empty() => true,
            AliasKind::Reference => {
                let found = filling.find_reference(with).filter(|&found| with.world.status(found).is_some());
                let Some(reference) = found else { return false };
                if matches!(alias.fill, Fill::Created { .. }) {
                    created.push(reference);
                }
                if let Some(state) = self.states.get_mut(&id.quest) {
                    state.filled[place].push(reference);
                    if let Some(other) = alias.added_to {
                        state.add(record, other, reference);
                    }
                }
                true
            }
            AliasKind::Location if is_up_to_another || state.place(alias.number).is_some() => true,
            AliasKind::Location => {
                let Some(found) = filling.find_place(with) else { return false };
                if let Some(state) = self.states.get_mut(&id.quest) {
                    state.places.insert(alias.number, found);
                    state.places.extend(alias.added_to.map(|other| (other, found)));
                }
                true
            }
        }
    }
}

impl State {
    /// Lets another alias of the quest stand for this too, or instead if it is for a single one.
    fn add(&mut self, record: &Quest, alias: u32, reference: FormId) {
        let Some(place) = alias_place(record, alias) else { return };
        let filled = &mut self.filled[place];
        if matches!(record.aliases[place].kind, AliasKind::References(_)) {
            if !filled.contains(&reference) {
                filled.push(reference);
            }
        } else if let Some(first) = filled.first_mut() {
            *first = reference;
        } else {
            filled.push(reference);
        }
    }

    /// Whether all aliases that others should fill were filled, apart from those that may stay empty.
    fn has_what_others_fill(&self, record: &Quest) -> bool {
        let stands_for_something = |alias: &Alias| {
            alias_flags(record, alias).contains(AliasFlags::FILLED_BY_ANOTHER)
                || self.reference(record, alias.number).is_some()
                || self.place(alias.number).is_some()
        };
        let filling = record.aliases.iter().filter(|alias| stands_for_something(alias));
        let filled: BTreeSet<u32> = filling.filter_map(|alias| alias.added_to).collect();
        record.aliases.iter().all(|alias| {
            let flags = alias_flags(record, alias);
            !flags.contains(AliasFlags::FILLED_BY_ANOTHER)
                || flags.contains(AliasFlags::OPTIONAL)
                || filled.contains(&alias.number)
        })
    }
}

/// What the conditions of an alias are, if it has any.
fn conditions(alias: &Alias) -> Option<&Conditions> {
    alias.conditions.as_ref().filter(|conditions| !conditions.0.is_empty())
}

impl Filling<'_> {
    /// Looks for what the alias may stand for. For an alias for several, they are in `chosen`, unless there is a single
    /// one that it can have at all.
    fn find_reference(&mut self, with: &mut Surroundings<'_>) -> Option<FormId> {
        match self.alias.fill {
            Fill::Forced(reference) => self.forced(reference, with.world),
            Fill::External { quest, alias } => self.shared_with(quest?.id, alias, with),
            Fill::FromAlias { alias, filter } => {
                let meaning = filter?;
                if !self.holds_for(Some(PLAYER), with.world) {
                    return None;
                }
                let place = self.state.place(alias)?;
                let mut candidates = with.world.special_references(place, meaning.id);
                candidates.retain(|&candidate| {
                    with.world.status(candidate).is_some_and(|status| self.allows(candidate, status))
                });
                self.choose(candidates, with)
            }
            Fill::FromEvent { event, data } => self.named_by_event(event, data, with),
            Fill::Near { alias, kind } => self.near(alias, kind, with),
            Fill::Created { object, at, level } => self.created(object?.id, at, level, with),
            Fill::Unique(person) => {
                let person = person.filter(|&person| is_unique(person.id, with));
                self.only_one(person?.id, with.world)
            }
            Fill::Conditions { closest_to } => self.by_conditions(closest_to, with),
        }
    }

    fn holds_for(&self, subject: Option<FormId>, world: &dyn World) -> bool {
        let asked = Asked { subject, quest: Some((self.quest, self.state)), event: self.event, ..Asked::default() };
        conditions(self.alias).is_none_or(|conditions| world.holds(conditions, &asked))
    }

    /// Whether the alias can stand for something that is like this, whatever its conditions are.
    fn allows(&self, reference: FormId, status: Status) -> bool {
        let allows = |flag| self.flags.contains(flag);
        (allows(AliasFlags::TAKES_RESERVED) || !self.quests.is_reserved(reference))
            && (allows(AliasFlags::TAKES_DEAD) || !status.contains(Status::DEAD))
            && (allows(AliasFlags::TAKES_DISABLED) || !status.contains(Status::DISABLED))
            && (allows(AliasFlags::TAKES_DESTROYED) || !status.contains(Status::DESTROYED))
    }

    /// The same for something that is in memory. Somebody dead who comes back is as good as alive.
    fn can_be(&self, reference: FormId, world: &dyn World) -> bool {
        world.status(reference).is_some_and(|mut status| {
            if status.contains(Status::COMES_BACK) {
                status.remove(Status::DEAD);
            }
            !status.contains(Status::DELETED) && self.allows(reference, status)
        })
    }

    /// Whether the alias can stand for this although others of the quest may.
    fn may_be_used(&self, reference: FormId) -> bool {
        self.flags.contains(AliasFlags::TAKES_USED) || !(self.state.has(reference) || self.chosen.contains(&reference))
    }

    /// How many are wanted of so many.
    fn wanted(&self, count: usize) -> usize {
        match self.alias.kind {
            AliasKind::References(0) => count.max(1),
            AliasKind::References(most) if count > 0 => most.into(),
            _ => 1,
        }
    }

    fn take(&mut self, reference: FormId) {
        if matches!(self.alias.kind, AliasKind::References(_)) {
            self.chosen.push(reference);
        }
    }

    /// Draws as many as are wanted that no other alias of the quest stands for.
    fn choose(&mut self, mut candidates: Vec<FormId>, with: &mut Surroundings<'_>) -> Option<FormId> {
        let mut wanted = self.wanted(candidates.len());
        let mut last = None;
        // Each is drawn once, but some can be there twice.
        let mut drawn = BTreeSet::new();
        while wanted > 0 && !candidates.is_empty() {
            let candidate = draw(&mut candidates, with);
            if !drawn.contains(&candidate) && self.may_be_used(candidate) {
                drawn.insert(candidate);
                self.take(candidate);
                last = Some(candidate);
                wanted -= 1;
            }
        }
        last
    }

    fn forced(&self, reference: Option<Link<Any>>, world: &dyn World) -> Option<FormId> {
        let reference = reference?.id;
        let status = world.status(reference)?;
        let is_gone = status.contains(Status::DELETED) && !status.contains(Status::ACTOR | Status::COMES_BACK);
        let is_free =
            self.flags.contains(AliasFlags::TAKES_RESERVED) || (!self.quests.is_reserved(reference) && !is_gone);
        (is_free && self.holds_for(Some(reference), world)).then_some(reference)
    }

    fn shared_with(&self, quest: FormId, alias: u32, with: &Surroundings<'_>) -> Option<FormId> {
        let record = with.forms.quests.get(quest)?;
        let reference = self.quests.get(quest)?.reference(&record.data, alias);
        reference.filter(|_| alias != u32::MAX && self.holds_for(reference, with.world))
    }

    fn named_by_event(&mut self, kind: [u8; 4], member: [u8; 4], with: &mut Surroundings<'_>) -> Option<FormId> {
        let event = self.event.filter(|event| event.kind.letters == kind)?;
        let found = if member == ANY_REFERENCE {
            let mut candidates: Vec<_> = event.references().collect();
            candidates.retain(|&candidate| self.holds_for(Some(candidate), with.world));
            let mut wanted = self.wanted(candidates.len());
            let mut last = None;
            while wanted > 0 && !candidates.is_empty() {
                let candidate = draw(&mut candidates, with);
                self.take(candidate);
                last = Some(candidate);
                wanted -= 1;
            }
            last
        } else {
            event.reference(member).filter(|&reference| self.holds_for(Some(reference), with.world))
        };
        found.filter(|&found| self.can_be(found, with.world))
    }

    fn near(&mut self, alias: u32, kind: u32, with: &mut Surroundings<'_>) -> Option<FormId> {
        /// What is linked to the other alias.
        const LINKED_TO: u32 = 0;
        /// What the other alias is linked to.
        const LINKS: u32 = 1;

        let other = self.state.reference(self.record, alias)?;
        let mut candidates = match kind {
            LINKED_TO => with.world.linked_to(other),
            LINKS => with.world.links(other),
            _ => return None,
        };
        candidates.retain(|&candidate| self.is_good(candidate, with.world));
        let mut wanted = self.wanted(candidates.len());
        let mut last = None;
        while wanted > 0 && !candidates.is_empty() {
            let candidate = draw(&mut candidates, with);
            // As in the original, the last one is also taken if another alias of the quest stands for it.
            last = Some(candidate);
            if self.may_be_used(candidate) {
                self.take(candidate);
                wanted -= 1;
            }
        }
        last
    }

    fn created(&mut self, object: FormId, at: u32, level: u32, with: &mut Surroundings<'_>) -> Option<FormId> {
        let at_alias = if at & !IS_INSIDE == PLAYER_ALIAS & !IS_INSIDE { PLAYER_ALIAS } else { at & !IS_INSIDE };
        let holds = self.holds_for(Some(PLAYER), with.world);
        let other = self.state.reference(self.record, at_alias).filter(|_| holds)?;
        let creation = Creation {
            object,
            at: other,
            is_inside: at & IS_INSIDE != 0,
            level,
            is_disabled: self.flags.contains(AliasFlags::INITIALLY_DISABLED),
            is_transient: self.flags.contains(AliasFlags::TRANSIENT),
        };
        let mut last = None;
        for _ in 0..self.wanted(1) {
            if let Some(created) = with.world.create(&creation) {
                self.take(created);
                last = Some(created);
            }
        }
        last
    }

    fn only_one(&self, person: FormId, world: &dyn World) -> Option<FormId> {
        if !self.holds_for(Some(PLAYER), world) {
            return None;
        }
        match world.loaded_person(person) {
            Some(reference) => {
                let status = world.status(reference)?;
                let is_there = !status.contains(Status::DELETED);
                (is_there && self.allows(reference, status - Status::DESTROYED)).then_some(reference)
            }
            None => {
                let (_, reference) = world.unloaded_people().into_iter().find(|&(found, _)| found == person)?;
                self.allows(reference, world.status(reference)? - Status::DESTROYED).then_some(reference)
            }
        }
    }

    /// Whether the alias can stand for this, and its conditions hold for it.
    fn is_good(&self, reference: FormId, world: &dyn World) -> bool {
        reference != PLAYER
            && world.status(reference).is_some_and(|status| !status.contains(Status::DELETED))
            && self.holds_for(Some(reference), world)
            && self.can_be(reference, world)
    }

    fn by_conditions(&mut self, closest_to: Option<u32>, with: &mut Surroundings<'_>) -> Option<FormId> {
        let allows = |flag| self.flags.contains(flag);
        let only_actors = allows(AliasFlags::ONLY_ACTORS);
        let mut loaded = with.world.search(if only_actors { Search::LoadedActors } else { Search::Loaded });
        let mut people = Vec::new();
        if !allows(AliasFlags::ONLY_LOADED) {
            loaded.extend(with.world.search(if only_actors { Search::Actors } else { Search::Persistent }));
            people = with.world.unloaded_people();
            people.retain(|&(person, reference)| self.is_good_unloaded(person, reference, with.world));
        }
        loaded.retain(|&candidate| self.is_good(candidate, with.world));
        let close_to = if allows(AliasFlags::CLOSEST_TO_PLAYER) {
            Some(PLAYER)
        } else {
            closest_to.and_then(|alias| self.state.reference(self.record, alias))
        };
        match close_to.filter(|&other| with.world.status(other).is_some()) {
            Some(other) => self.closest(loaded, other, with),
            None => self.draw_any(loaded, people.into_iter().map(|(_, reference)| reference).collect(), with),
        }
    }

    /// Whether the alias can stand for somebody who is not loaded.
    fn is_good_unloaded(&self, person: FormId, reference: FormId, world: &dyn World) -> bool {
        let status = world.status(reference).unwrap_or_default();
        let asked = Asked {
            subject: Some(reference),
            person: Some(person),
            quest: Some((self.quest, self.state)),
            event: self.event,
            ..Asked::default()
        };
        self.allows(reference, status - Status::DESTROYED)
            && conditions(self.alias).is_none_or(|conditions| world.holds(conditions, &asked))
    }

    /// Takes those that are closest to another reference. Who is not loaded has no place, and is never among them.
    fn closest(&mut self, mut candidates: Vec<FormId>, other: FormId, with: &mut Surroundings<'_>) -> Option<FormId> {
        let wanted = self.wanted(candidates.len());
        if wanted > 1 {
            sort(&mut candidates, &|a, b| {
                let [a, b] = [a, b].map(|candidate| with.world.distance_squared(candidate, other));
                a.total_cmp(&b)
            });
            for candidate in candidates {
                let has_enough = self.chosen.len() == wanted;
                if !has_enough && !self.chosen.contains(&candidate) && self.may_be_used(candidate) {
                    self.take(candidate);
                }
            }
            return self.chosen.last().copied();
        }
        candidates.retain(|&candidate| self.may_be_used(candidate));
        let mut closest = None;
        let mut shortest = f32::MAX;
        for &candidate in &candidates {
            let distance = with.world.distance_squared(candidate, other);
            if distance < shortest {
                (closest, shortest) = (Some(candidate), distance);
            }
        }
        if closest.is_none() && !candidates.is_empty() {
            let place = with.random.below(candidates.len() as u32);
            closest = candidates.get(place as usize).copied();
        }
        closest
    }

    /// Draws from those that are loaded and those that are not as if they were in one list.
    fn draw_any(
        &mut self,
        mut loaded: Vec<FormId>,
        mut unloaded: Vec<FormId>,
        with: &mut Surroundings<'_>,
    ) -> Option<FormId> {
        let mut left = loaded.len() + unloaded.len();
        let mut wanted = self.wanted(left);
        let mut last = None;
        let mut drawn = BTreeSet::new();
        while left > 0 && wanted > 0 {
            let place = with.random.below(left as u32) as usize;
            let candidate = if place < loaded.len() {
                loaded.swap_remove(place)
            } else {
                unloaded.swap_remove(place - loaded.len())
            };
            left -= 1;
            if self.may_be_used(candidate) && drawn.insert(candidate) {
                self.take(candidate);
                last = Some(candidate);
                wanted -= 1;
            }
        }
        last
    }

    /// Looks for a place that the alias may stand for.
    fn find_place(&self, with: &mut Surroundings<'_>) -> Option<FormId> {
        match self.alias.fill {
            Fill::External { quest, alias } => {
                self.quests.get(quest?.id)?.place(alias).filter(|&place| is_place(place, with))
            }
            Fill::Forced(place) => {
                let place = place?.id;
                let is_free = self.flags.contains(AliasFlags::TAKES_RESERVED) || !self.quests.is_reserved(place);
                (is_free && is_place(place, with)).then_some(place)
            }
            Fill::FromAlias { alias, filter } => {
                let reference = self.state.reference(self.record, alias)?;
                let mut place = with.world.place_of(reference)?;
                if let Some(keyword) = filter {
                    while !with.world.has_keyword(place, keyword.id) {
                        place = with.world.place_around(place)?;
                    }
                }
                self.can_be_place(place, with.world).then_some(place)
            }
            Fill::FromEvent { event, data } => {
                let happened = self.event.filter(|happened| happened.kind.letters == event && data != NO_MEMBER)?;
                match happened.form(data)? {
                    (Member::Place, place) => {
                        let holds = self.holds_at(place, with.world);
                        (holds && self.can_be_place(place, with.world)).then_some(place)
                    }
                    (Member::Keyword, keyword) => self.place_by_conditions(Some(keyword), None, with),
                    (Member::Reference | Member::Form | Member::Number, _) => None,
                }
            }
            Fill::Conditions { closest_to } => self.place_by_conditions(None, closest_to, with),
            Fill::Created { .. } | Fill::Unique(_) | Fill::Near { .. } => None,
        }
    }

    fn can_be_place(&self, place: FormId, world: &dyn World) -> bool {
        (self.flags.contains(AliasFlags::TAKES_RESERVED) || !self.quests.is_reserved(place))
            && (self.flags.contains(AliasFlags::TAKES_CLEARED) || !world.is_cleared(place))
    }

    fn holds_at(&self, place: FormId, world: &dyn World) -> bool {
        let asked =
            Asked { place: Some(place), quest: Some((self.quest, self.state)), event: self.event, ..Asked::default() };
        conditions(self.alias).is_none_or(|conditions| world.holds(conditions, &asked))
    }

    /// Chooses among all places, those that are not cleared first.
    fn place_by_conditions(
        &self,
        keyword: Option<FormId>,
        closest_to: Option<u32>,
        with: &mut Surroundings<'_>,
    ) -> Option<FormId> {
        let world = &*with.world;
        let mut places = world.places();
        places.retain(|&place| {
            keyword.is_none_or(|keyword| world.has_keyword(place, keyword))
                && self.can_be_place(place, world)
                && self.holds_at(place, world)
        });
        let (cleared, uncleared): (Vec<_>, Vec<_>) = places.into_iter().partition(|&place| world.is_cleared(place));
        let mut places = if uncleared.is_empty() { cleared } else { uncleared };
        let is_free = |place| {
            self.flags.contains(AliasFlags::TAKES_USED) || !self.state.places.values().any(|&used| used == place)
        };
        let Some(close_to) = closest_to.filter(|&alias| self.exists(alias)) else {
            while !places.is_empty() {
                let place = draw(&mut places, with);
                if is_free(place) {
                    return Some(place);
                }
            }
            return None;
        };
        let close_to =
            self.state.place(close_to).map_or(self.state.reference(self.record, close_to), |place| world.marker(place));
        if let Some(other) = close_to.filter(|&other| world.status(other).is_some()) {
            let distance = |place| {
                let squared = world.distance_squared(world.marker(place)?, other);
                (squared < f32::MAX).then(|| squared.sqrt())
            };
            sort(&mut places, &|a, b| match (distance(a), distance(b)) {
                // Those less than a unit apart count as equally far away.
                (Some(a), Some(b)) => without_fraction(a - b).cmp(&0),
                (a, b) => a.is_none().cmp(&b.is_none()),
            });
        }
        // In the original, the last one takes the place of one that cannot be used. So if the closest is used already, the
        // one that is farthest away is tried next.
        while let Some(&place) = places.first() {
            if is_free(place) {
                return Some(place);
            }
            places.swap_remove(0);
        }
        None
    }

    fn exists(&self, alias: u32) -> bool {
        alias == PLAYER_ALIAS || alias_place(self.record, alias).is_some()
    }
}

/// Sorts as the original does. Which of several that are equally far away is first matters, as often all places are: there
/// is no distance between two worlds.
fn sort(items: &mut [FormId], order: &impl Fn(FormId, FormId) -> Ordering) {
    if items.len() < 2 {
        return;
    }
    let (mut low, mut high) = (0, items.len() - 1);
    while low < high {
        while low < high && order(items[high], items[0]).is_gt() {
            high -= 1;
        }
        while low < high && order(items[low], items[0]).is_le() {
            low += 1;
        }
        items.swap(low, high);
    }
    items.swap(0, high);
    let (before, after) = items.split_at_mut(high);
    sort(before, order);
    sort(&mut after[1..], order);
}

/// Draws one. The last of the others takes its place, as in the original.
fn draw(candidates: &mut Vec<FormId>, with: &mut Surroundings<'_>) -> FormId {
    let place = with.random.below(candidates.len() as u32);
    candidates.swap_remove(place as usize)
}

/// Whether there is such a place.
fn is_place(place: FormId, with: &Surroundings<'_>) -> bool {
    with.forms.locations.get(place).is_some_and(|place| !place.is_deleted())
}

/// Whether there is only one of somebody.
fn is_unique(person: FormId, with: &Surroundings<'_>) -> bool {
    /// The flag of somebody who is there only once.
    const UNIQUE: u32 = 1 << 5;

    with.forms.people.get(person).is_some_and(|person| person.data.stats.flags & UNIQUE != 0)
}

impl State {
    /// Whether the quest can begin, now or again.
    pub(super) fn can_start(&self) -> bool {
        !self.flags.contains(QuestFlags::RUNS_ONCE) || !self.has_run
    }
}
