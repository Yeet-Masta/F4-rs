//! What aliases stand for, and what follows from it.

use f4_forms::{
    FormId, Forms,
    alias::{Alias, AliasKind, Fill},
};

use super::{
    Quests, Request, Surroundings,
    flags::AliasFlags,
    request::RoleChange,
    state::{alias_flags, alias_place},
    world::{PLAYER, Status},
};

/// An alias of a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AliasId {
    /// The quest.
    pub quest: FormId,
    /// The number of the alias there.
    pub number: u32,
}

/// The record of an alias and where it is in that of the quest.
struct Found<'f> {
    place: usize,
    record: &'f Alias,
    flags: AliasFlags,
}

fn find(alias: AliasId, forms: &Forms) -> Option<Found<'_>> {
    let quest = &forms.quests.get(alias.quest)?.data;
    let place = alias_place(quest, alias.number)?;
    let record = &quest.aliases[place];
    Some(Found { place, record, flags: alias_flags(quest, record) })
}

impl Found<'_> {
    fn is_for_several(&self) -> bool {
        matches!(self.record.kind, AliasKind::References(_))
    }
}

impl Quests {
    /// The aliases that stand for a reference, of all quests, in the order in which they began to.
    pub fn roles(&self, reference: FormId) -> &[AliasId] {
        self.roles.get(&reference).map_or(&[], Vec::as_slice)
    }

    /// Whether an alias does not want others to choose this.
    ///
    /// Nothing is reserved while the quests begin that start with the game, and the player never is.
    pub fn is_reserved(&self, form: FormId) -> bool {
        self.running.has_begun && form != PLAYER && self.reserved.contains_key(&form)
    }

    fn reserve(&mut self, form: FormId) {
        *self.reserved.entry(form).or_default() += 1;
    }

    fn release(&mut self, form: FormId) {
        if let Some(count) = self.reserved.get_mut(&form) {
            *count -= 1;
            if *count == 0 {
                self.reserved.remove(&form);
            }
        }
    }

    /// What the aliases of a quest stand for that do not want others to choose it.
    fn wanted(&self, quest: FormId, forms: &Forms) -> Vec<FormId> {
        let (Some(state), Some(record)) = (self.get(quest), forms.quests.get(quest)) else { return Vec::new() };
        let aliases = record.data.aliases.iter().zip(&state.filled);
        let reserving =
            aliases.filter(|(alias, _)| AliasFlags::from_bits_retain(alias.flags).contains(AliasFlags::RESERVES));
        let forms = reserving.flat_map(|(alias, filled)| match alias.kind {
            AliasKind::Location => state.place(alias.number).into_iter().collect(),
            AliasKind::Reference | AliasKind::References(_) => filled.clone(),
        });
        forms.collect()
    }

    pub(super) fn reserve_all(&mut self, quest: FormId, forms: &Forms) {
        self.wanted(quest, forms).into_iter().for_each(|form| self.reserve(form));
    }

    fn release_all(&mut self, quest: FormId, forms: &Forms) {
        self.wanted(quest, forms).into_iter().for_each(|form| self.release(form));
    }

    /// Lets an alias stand for a reference, whatever it stood for before. Nothing happens if it is for several or for
    /// a place.
    pub fn force_reference(&mut self, alias: AliasId, reference: FormId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms).filter(|found| found.record.kind == AliasKind::Reference) else {
            return;
        };
        let Some(state) = self.states.get(&alias.quest) else { return };
        if state.filled[found.place].first() != Some(&reference) {
            self.take_first(alias, &found, with);
            if let Some(state) = self.states.get_mut(&alias.quest) {
                state.filled[found.place].push(reference);
            }
            self.give(alias, &found, reference, with);
        }
        self.update_followers(alias, with);
    }

    /// Empties an alias for a single reference.
    pub fn clear_reference(&mut self, alias: AliasId, with: &mut Surroundings<'_>) {
        if let Some(found) = find(alias, with.forms).filter(|found| !found.is_for_several()) {
            self.take_first(alias, &found, with);
        }
    }

    /// Takes the first reference out of an alias.
    fn take_first(&mut self, alias: AliasId, found: &Found<'_>, with: &mut Surroundings<'_>) {
        let Some(state) = self.states.get(&alias.quest) else { return };
        let Some(&reference) = state.filled[found.place].first() else { return };
        if with.world.status(reference).is_some() {
            self.take(alias, found, reference, with);
        }
        if let Some(state) = self.states.get_mut(&alias.quest) {
            state.filled[found.place].remove(0);
        }
        self.update_followers(alias, with);
    }

    /// Adds a reference to an alias for several.
    pub fn add_reference(&mut self, alias: AliasId, reference: FormId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms).filter(Found::is_for_several) else { return };
        let Some(state) = self.states.get_mut(&alias.quest) else { return };
        if !state.filled[found.place].contains(&reference) {
            state.filled[found.place].push(reference);
            self.give(alias, &found, reference, with);
        }
        self.update_followers(alias, with);
    }

    /// Takes a reference out of an alias for several.
    pub fn remove_reference(&mut self, alias: AliasId, reference: FormId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms).filter(Found::is_for_several) else { return };
        self.take(alias, &found, reference, with);
        if let Some(state) = self.states.get_mut(&alias.quest) {
            let filled = &mut state.filled[found.place];
            if let Some(place) = filled.iter().position(|&filled| filled == reference) {
                filled.remove(place);
            }
        }
        self.update_followers(alias, with);
    }

    /// Takes all references out of an alias for several.
    pub fn clear_references(&mut self, alias: AliasId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms).filter(Found::is_for_several) else { return };
        let Some(state) = self.states.get(&alias.quest) else { return };
        for reference in state.filled[found.place].clone() {
            if with.world.status(reference).is_some() {
                self.take(alias, &found, reference, with);
            }
        }
        if let Some(state) = self.states.get_mut(&alias.quest) {
            state.filled[found.place].clear();
        }
        self.update_followers(alias, with);
    }

    /// Lets an alias for a place stand for this one.
    pub fn force_place(&mut self, alias: AliasId, place: FormId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms).filter(|found| found.record.kind == AliasKind::Location) else {
            return;
        };
        self.take_place(alias, &found, with);
        if let Some(state) = self.states.get_mut(&alias.quest) {
            state.places.insert(alias.number, place);
        }
        if found.flags.contains(AliasFlags::RESERVES) {
            self.reserve(place);
        }
        self.update_name(alias, &found, with);
        self.update_followers(alias, with);
    }

    /// Empties an alias for a place.
    pub fn clear_place(&mut self, alias: AliasId, with: &mut Surroundings<'_>) {
        if let Some(found) = find(alias, with.forms).filter(|found| found.record.kind == AliasKind::Location) {
            self.take_place(alias, &found, with);
        }
    }

    fn take_place(&mut self, alias: AliasId, found: &Found<'_>, with: &mut Surroundings<'_>) {
        let place = self.states.get_mut(&alias.quest).and_then(|state| state.places.remove(&alias.number));
        if let Some(place) = place.filter(|_| found.flags.contains(AliasFlags::RESERVES)) {
            self.release(place);
        }
        self.update_followers(alias, with);
    }

    /// Does what follows when an alias of a quest that goes on begins to stand for a reference.
    fn give(&mut self, alias: AliasId, found: &Found<'_>, reference: FormId, with: &mut Surroundings<'_>) {
        if !self.is_shared(alias, reference, with.forms) {
            self.requests.push(Request::Keep { quest: alias.quest, reference });
        }
        self.begin_role(alias, found, reference, with);
        if found.flags.contains(AliasFlags::RESERVES) {
            self.reserve(reference);
        }
        self.update_name(alias, found, with);
        self.requests.push(Request::SceneActorChanged(alias));
    }

    /// Does what follows when an alias of a quest that goes on no longer stands for a reference.
    fn take(&mut self, alias: AliasId, found: &Found<'_>, reference: FormId, with: &Surroundings<'_>) {
        self.end_role(alias, found, reference, with);
        if found.flags.contains(AliasFlags::RESERVES) {
            self.release(reference);
        }
        self.let_go(alias, reference, with.forms);
    }

    /// Whether another alias of the quest stands for a reference.
    fn is_shared(&self, alias: AliasId, reference: FormId, forms: &Forms) -> bool {
        self.get(alias.quest).zip(forms.quests.get(alias.quest)).is_some_and(|(state, record)| {
            let mut aliases = record.data.aliases.iter().zip(&state.filled);
            aliases.any(|(other, filled)| other.number != alias.number && filled.contains(&reference))
        })
    }

    fn let_go(&mut self, alias: AliasId, reference: FormId, forms: &Forms) {
        if !self.is_shared(alias, reference, forms) {
            self.requests.push(Request::LetGo { quest: alias.quest, reference });
        }
    }

    /// Gives a reference what the alias has for it, unless it has that already.
    fn begin_role(&mut self, alias: AliasId, found: &Found<'_>, reference: FormId, with: &Surroundings<'_>) {
        let roles = self.roles.entry(reference).or_default();
        if roles.contains(&alias) {
            return;
        }
        roles.push(alias);
        let gifts = &found.record.gifts;
        let mut changes = vec![RoleChange::Begins];
        if with.world.status(reference).is_some_and(|status| status.contains(Status::ACTOR)) {
            changes.extend(gifts.factions.iter().flatten().copied().map(RoleChange::Joins));
            changes.extend(gifts.spells.iter().flatten().copied().map(RoleChange::Learns));
            changes.push(RoleChange::Reconsiders);
        }
        if !gifts.contents.items.is_empty() {
            changes.push(RoleChange::GetsItems);
        }
        if gifts.name.is_some() || found.flags.contains(AliasFlags::USES_STORED_TEXT) {
            changes.push(RoleChange::GetsName);
        }
        self.requests.extend(changes.into_iter().map(|change| Request::Role { alias, reference, change }));
    }

    /// Takes from a reference what the alias gave it.
    fn end_role(&mut self, alias: AliasId, found: &Found<'_>, reference: FormId, with: &Surroundings<'_>) {
        let Some(roles) = self.roles.get_mut(&reference) else { return };
        let Some(place) = roles.iter().position(|&role| role == alias) else { return };
        roles.remove(place);
        if roles.is_empty() {
            self.roles.remove(&reference);
        }
        let gifts = &found.record.gifts;
        let mut changes = Vec::new();
        if with.world.status(reference).is_some_and(|status| status.contains(Status::ACTOR)) {
            changes.push(RoleChange::Reconsiders);
            changes.extend(gifts.factions.iter().flatten().copied().map(RoleChange::Leaves));
            changes.extend(gifts.spells.iter().flatten().copied().map(RoleChange::Forgets));
        }
        if found.flags.contains(AliasFlags::TAKES_NAME_BACK) {
            changes.push(RoleChange::LosesName);
        }
        changes.push(RoleChange::Ends);
        self.requests.extend(changes.into_iter().map(|change| Request::Role { alias, reference, change }));
    }

    /// Lets texts of the quest have the name of what the alias stands for now.
    fn update_name(&mut self, alias: AliasId, found: &Found<'_>, with: &Surroundings<'_>) {
        if !found.flags.contains(AliasFlags::STORES_NAME) {
            return;
        }
        let Some((state, record)) = self.both(alias.quest, with.forms) else { return };
        let form = state.form_with_name(&record.data, found.record, with.world);
        if let Some(text) = state.texts.current_mut() {
            text.set_name(alias.number, form);
            self.requests.push(Request::NamesChanged(alias.quest));
        }
    }

    /// Goes on with a quest whose references are loaded: they get what the aliases have for them, and the texts of the
    /// quest get their names.
    pub fn loaded(&mut self, quest: FormId, with: &mut Surroundings<'_>) {
        let Some(record) = with.forms.quests.get(quest) else { return };
        if !self.get(quest).is_some_and(|state| state.is_loading) {
            return;
        }
        self.release_all(quest, with.forms);
        let aliases = || record.data.aliases.iter().enumerate().filter(|(_, alias)| alias.kind != AliasKind::Location);
        let found = |(place, alias)| Found { place, record: alias, flags: alias_flags(&record.data, alias) };
        let (mut first, mut created, mut from_others) = (Vec::new(), Vec::new(), Vec::new());
        for found in aliases().map(found) {
            if found.flags.contains(AliasFlags::FILLED_BY_ANOTHER) {
                from_others.push(found);
            } else if matches!(found.record.fill, Fill::Created { .. }) {
                created.push(found);
            } else {
                first.push(found);
            }
        }
        for found in first.iter().chain(&created).chain(&from_others) {
            self.begin_roles(quest, found, with);
        }
        self.reserve_all(quest, with.forms);
        if let Some((state, _)) = self.both(quest, with.forms) {
            state.collect_texts(&record.data, with.world);
            state.is_loading = false;
        }
        for alias in &record.data.aliases {
            let id = AliasId { quest, number: alias.number };
            self.follow_external(id, alias, with);
            self.update_followers(id, with);
        }
    }

    /// Gives all references of an alias what it has for them. Those that are gone by now leave it.
    fn begin_roles(&mut self, quest: FormId, found: &Found<'_>, with: &Surroundings<'_>) {
        let Some(state) = self.states.get_mut(&quest) else { return };
        let filled = &mut state.filled[found.place];
        filled.retain(|&reference| with.world.status(reference).is_some());
        // As in the original, of several that other aliases are added to, only the first gets what the alias has for them.
        let most = if found.flags.contains(AliasFlags::FILLED_BY_ANOTHER) { 1 } else { filled.len() };
        for reference in filled.iter().take(most).copied().collect::<Vec<_>>() {
            self.begin_role(AliasId { quest, number: found.record.number }, found, reference, with);
        }
    }

    /// Empties all aliases of a quest that has ended.
    pub fn clear_aliases(&mut self, quest: FormId, with: &mut Surroundings<'_>) {
        let Some(record) = with.forms.quests.get(quest) else { return };
        self.release_all(quest, with.forms);
        for (place, alias) in record.data.aliases.iter().enumerate() {
            let Some(state) = self.states.get_mut(&quest) else { return };
            let found = Found { place, record: alias, flags: alias_flags(&record.data, alias) };
            let mut left = std::mem::take(&mut state.filled[place]);
            while !left.is_empty() {
                // After the first, the original goes on from the last one back.
                let reference = left.swap_remove(0);
                let id = AliasId { quest, number: alias.number };
                self.end_role(id, &found, reference, with);
                if !left.contains(&reference) {
                    self.let_go(id, reference, with.forms);
                }
            }
        }
        if let Some(state) = self.states.get_mut(&quest) {
            state.places.clear();
            (state.event, state.is_loading) = (None, false);
        }
        for alias in &record.data.aliases {
            let id = AliasId { quest, number: alias.number };
            if let Some(other) = external(alias)
                && let Some(followers) = self.followers.get_mut(&other)
            {
                followers.retain(|&follower| follower != id);
                if followers.is_empty() {
                    self.followers.remove(&other);
                }
            }
            self.update_followers(id, with);
        }
    }

    /// Lets an alias follow the one of another quest that it was filled from, if it should.
    fn follow_external(&mut self, id: AliasId, alias: &Alias, with: &mut Surroundings<'_>) {
        if !AliasFlags::from_bits_retain(alias.flags).contains(AliasFlags::FOLLOWS_EXTERNAL) {
            return;
        }
        let Some(other) = external(alias).filter(|&other| find(other, with.forms).is_some()) else { return };
        let followers = self.followers.entry(other).or_default();
        if !followers.contains(&id) {
            followers.push(id);
        }
        self.follow(id, other, with);
    }

    /// Tells the aliases of other quests that follow this one.
    fn update_followers(&mut self, alias: AliasId, with: &mut Surroundings<'_>) {
        for follower in self.followers.get(&alias).cloned().unwrap_or_default() {
            self.follow(follower, alias, with);
        }
    }

    /// Lets an alias stand for what another one stands for.
    fn follow(&mut self, alias: AliasId, other: AliasId, with: &mut Surroundings<'_>) {
        let Some(found) = find(alias, with.forms) else { return };
        let (Some(state), Some(other_state)) = (self.get(alias.quest), self.get(other.quest)) else { return };
        let Some(other_quest) = with.forms.quests.get(other.quest) else { return };
        if !state.is_enabled() {
            return;
        }
        let is_ready = other_state.is_enabled() && !other_state.is_loading;
        match found.record.kind {
            AliasKind::Location => {
                let new = other_state.place(other.number).filter(|_| other_state.is_enabled());
                match (new, state.place(alias.number)) {
                    (new, old) if new == old => {}
                    (Some(new), _) => self.force_place(alias, new, with),
                    (None, _) => self.clear_place(alias, with),
                }
            }
            AliasKind::Reference => {
                let new = other_state.reference(&other_quest.data, other.number).filter(|_| is_ready);
                match (new, state.filled[found.place].first().copied()) {
                    (new, old) if new == old => {}
                    (Some(new), _) => self.force_reference(alias, new, with),
                    (None, _) => self.clear_reference(alias, with),
                }
            }
            AliasKind::References(_) if is_ready => {
                let new = other_state.references(&other_quest.data, other.number).to_vec();
                let old = state.filled[found.place].clone();
                for &gone in old.iter().filter(|reference| !new.contains(reference)) {
                    self.remove_reference(alias, gone, with);
                }
                for &added in new.iter().filter(|reference| !old.contains(reference)) {
                    self.add_reference(alias, added, with);
                }
            }
            AliasKind::References(_) => {}
        }
    }
}

/// The alias of another quest that this one is filled from.
fn external(alias: &Alias) -> Option<AliasId> {
    match alias.fill {
        Fill::External { quest, alias } => Some(AliasId { quest: quest?.id, number: alias }),
        _ => None,
    }
}
